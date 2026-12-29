//! L'espace disque côté appli : lance l'analyse, garde son arbre en mémoire et répond à la page, sans les droits
//! administrateur. Rien ici ne modifie un fichier : la mise à la corbeille est dans menage.rs.
//!
//! La page ne désigne un dossier de l'analyse que par son numéro : son chemin se recompose ici. Un dossier à analyser
//! est un disque du PC, ou un dossier que la personne a choisi dans la fenêtre de Windows.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError,
};
use std::time::{Duration, Instant};

use aria_coeur::fenetre::taches::Tache;
use aria_coeur::fenetre::{Etat, fichiers, taches};
use aria_coeur::journal;
use aria_disque::analyse::{Cible, Compteurs, analyser, maintenant};
use aria_disque::arbre::{Arbre, Etape, GenreDeLigne, Id, Ligne, Mesure, RACINE, Tri, limiter, trier};
use aria_disque::carte::Bloc;
use aria_disque::doublons::Resultat;
use aria_disque::filtre::{Filtre, Filtres};
use aria_disque::lecture::{Element, Genre, Lecteur};
use aria_disque::recherche::{Criteres, Suivi, chercher};
use aria_disque::releve::{Famille, Part, Releve};
use aria_disque::volumes::{Disque, lister};
use aria_pc::inventaire::system32;
use aria_reglages::nettoyage::taille;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::menage::dans;
use crate::travaux::aboutir;

/// Le plus de lignes qu'un dossier montre ; le reste est réuni en une seule.
const LIGNES_MAX: usize = 500;

/// Le temps entre deux nouvelles de l'avancement.
const PAS: Duration = Duration::from_millis(200);

/// Le nom de la tâche. La page la retrouve par lui (`TACHE_ANALYSE`, dans espace.ts) pour montrer l'avancement.
const TACHE: &str = "Analyse de l'espace disque";

/// La relecture d'un seul dossier de l'analyse (`TACHE_TYPES`, dans espace.ts).
const TACHE_TYPES: &str = "Types et âge d'un dossier";

/// Une recherche dans l'analyse (`TACHE_RECHERCHE`, dans espace.ts).
const TACHE_RECHERCHE: &str = "Recherche dans l'espace disque";

/// Une seule opération à la fois : analyse, relecture d'un dossier, recherche ou mise à la corbeille.
static EN_COURS: Mutex<()> = Mutex::new(());

/// La dernière analyse, que la page consulte.
static DERNIERE: Mutex<Option<Arc<Analyse>>> = Mutex::new(None);

/// Le numéro de la dernière analyse lancée : une page restée sur une ancienne ne lit pas la nouvelle.
static NUMERO: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Analyse {
    /// Ce qui part à la corbeille en est retiré.
    arbre: RwLock<Arbre>,
    /// Les plus gros fichiers, les types et l'âge de toute l'analyse.
    releve: RwLock<Releve>,
    /// Le dernier dossier dont les types ont été demandés : il ne se relit pas à chaque clic.
    branche: Mutex<Option<(Id, Releve)>>,
    /// Les fichiers identiques de la dernière recherche. À verrouiller avant l'arbre, jamais après.
    doublons: Mutex<Option<Resultat>>,
    filtre: Filtre,
    bilan: Bilan,
}

impl Analyse {
    pub(crate) fn arbre(&self) -> RwLockReadGuard<'_, Arbre> {
        self.arbre.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn arbre_mut(&self) -> RwLockWriteGuard<'_, Arbre> {
        self.arbre.write().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn releve(&self) -> RwLockReadGuard<'_, Releve> {
        self.releve.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn releve_mut(&self) -> RwLockWriteGuard<'_, Releve> {
        self.releve.write().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn doublons(&self) -> MutexGuard<'_, Option<Resultat>> {
        self.doublons.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn filtre(&self) -> &Filtre {
        &self.filtre
    }

    /// L'analyse d'un dossier d'essai.
    #[cfg(test)]
    pub(crate) fn d_essai(dossier: &std::path::Path, filtres: Filtres) -> Self {
        let filtre = filtres.preparer(maintenant()).unwrap();
        let chemin: Vec<u16> = dossier.as_os_str().encode_wide().collect();
        let (arbre, releve) = analyser(
            Cible::Dossier(&chemin),
            &filtre,
            &Compteurs::default(),
            &AtomicBool::new(false),
        );
        let bilan = Bilan {
            numero: 0,
            arretee: false,
            duree_ms: 0,
            racine: arbre.ligne(RACINE).unwrap(),
            filtres,
        };
        Self {
            arbre: RwLock::new(arbre),
            releve: RwLock::new(releve),
            branche: Mutex::new(None),
            doublons: Mutex::new(None),
            filtre,
            bilan,
        }
    }

    /// Filtrée ou arrêtée : un dossier contient peut-être plus que ce qu'elle en dit.
    pub(crate) fn partielle(&self) -> bool {
        self.bilan.arretee || !self.filtre.inactif()
    }

    /// Le dossier dont les types sont gardés a peut-être changé.
    pub(crate) fn oublier_la_branche(&self) {
        *self.branche.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn chemin(&self, dossier: Id) -> Result<Vec<u16>, String> {
        self.arbre().chemin(dossier).ok_or_else(|| INCONNU.to_owned())
    }

    /// Le bilan, sa racine telle qu'elle est maintenant.
    fn bilan(&self) -> Bilan {
        let mut bilan = self.bilan.clone();
        if let Some(racine) = self.arbre().ligne(RACINE) {
            bilan.racine = racine;
        }
        bilan
    }
}

/// Ce que la personne demande d'analyser.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "genre", rename_all = "camelCase")]
pub enum Demande {
    /// Tous les disques internes et externes.
    Pc,
    Disque {
        chemin: String,
    },
    Dossier {
        chemin: PathBuf,
    },
}

/// Ce que la page montre d'une analyse finie ou arrêtée.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    pub numero: u32,
    /// Arrêtée avant la fin : les tailles ne disent que ce qui a été lu.
    pub arretee: bool,
    pub duree_ms: u64,
    pub racine: Ligne,
    /// Ce que l'analyse a laissé de côté.
    pub filtres: Filtres,
}

/// Les disques internes et externes du PC.
#[tauri::command(async)]
pub fn disques_du_pc() -> Vec<Disque> {
    lister()
}

/// La dernière analyse, si l'appli en garde une.
#[tauri::command]
pub fn derniere_analyse_de_l_espace() -> Option<Bilan> {
    derniere().map(|a| a.bilan())
}

/// Oublie la dernière analyse : la page le demande quand la fenêtre reste cachée, l'arbre d'un gros disque pesant des
/// dizaines de mégaoctets.
#[tauri::command]
pub fn oublier_l_espace() {
    *DERNIERE.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn derniere() -> Option<Arc<Analyse>> {
    DERNIERE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// L'analyse que la page consulte ; une autre l'a peut-être remplacée depuis.
pub(crate) fn consulter(numero: u32) -> Result<Arc<Analyse>, String> {
    derniere()
        .filter(|a| a.bilan.numero == numero)
        .ok_or_else(|| "Cette analyse n'est plus en mémoire : relance-la.".to_owned())
}

pub(crate) const INCONNU: &str = "Ce dossier ne fait pas, ou plus, partie de l'analyse.";

/// Ce qui sera analysé, une fois la demande vérifiée.
struct Travail {
    racines: Vec<Vec<u16>>,
    /// Plusieurs disques réunis.
    groupe: bool,
    /// Ce que le journal en dit : jamais le chemin d'un dossier de la personne.
    nom: String,
    /// La place déjà prise, pour estimer l'avancement ; inconnue pour un simple dossier.
    a_lire: Option<u64>,
}

/// Vérifie la demande contre les disques du PC. `accorde` dit si la personne a choisi ce dossier.
fn preparer(
    demande: &Demande,
    disques: &[Disque],
    accorde: impl Fn(&std::path::Path) -> bool,
) -> Result<Travail, String> {
    let utf16 = |texte: &str| texte.encode_utf16().collect::<Vec<u16>>();
    let pris = |d: &Disque| d.total.saturating_sub(d.libre);
    match demande {
        Demande::Pc if disques.is_empty() => Err("Aucun disque à analyser.".to_owned()),
        Demande::Pc => Ok(Travail {
            racines: disques.iter().map(|d| utf16(&d.chemin)).collect(),
            groupe: true,
            nom: "Ce PC".to_owned(),
            a_lire: Some(disques.iter().map(pris).sum()),
        }),
        Demande::Disque { chemin } => {
            let disque = disques
                .iter()
                .find(|d| d.chemin == *chemin)
                .ok_or_else(|| "Ce disque n'est plus là.".to_owned())?;
            Ok(Travail {
                racines: vec![utf16(&disque.chemin)],
                groupe: false,
                nom: format!("Disque {}", disque.chemin),
                a_lire: Some(pris(disque)),
            })
        }
        Demande::Dossier { chemin } => {
            if !accorde(chemin) {
                return Err("Choisis d'abord ce dossier.".to_owned());
            }
            if !chemin.is_dir() {
                return Err("Ce dossier n'est plus là.".to_owned());
            }
            Ok(Travail {
                racines: vec![chemin.as_os_str().encode_wide().collect()],
                groupe: false,
                nom: "Un dossier choisi".to_owned(),
                a_lire: None,
            })
        }
    }
}

/// Réserve le disque jusqu'à la fin de la garde.
pub(crate) fn reserver() -> Result<MutexGuard<'static, ()>, String> {
    match EN_COURS.try_lock() {
        Ok(garde) => Ok(garde),
        Err(TryLockError::Poisoned(e)) => Ok(e.into_inner()),
        Err(TryLockError::WouldBlock) => {
            Err("Une analyse, une recherche ou une mise à la corbeille tourne déjà.".to_owned())
        }
    }
}

/// Analyse ce qui est demandé, et garde le résultat pour la page. « Annuler » l'arrête : ce qui a été lu reste
/// consultable.
#[tauri::command(async)]
pub fn analyser_l_espace(
    app: AppHandle,
    etat: State<'_, Etat>,
    demande: Demande,
    filtres: Filtres,
) -> Result<Bilan, String> {
    let _seule = reserver()?;
    let filtre = filtres.preparer(maintenant())?;
    let mut travail = preparer(&demande, &lister(), |c| fichiers::accorde(&app, c))?;
    if !filtre.inactif() {
        // La place prise ne dit plus combien il reste à compter.
        travail.a_lire = None;
    }
    // L'ancienne libère sa mémoire avant que la nouvelle ne prenne la sienne.
    *DERNIERE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let tache = taches::commencer(&app, TACHE);
    tache.en_grand();
    tache.lecture_seule();
    let debut = Instant::now();
    let lue = suivre(&travail, &filtre, &tache).and_then(|(arbre, releve, arretee)| {
        let racine = arbre
            .ligne(RACINE)
            .ok_or_else(|| "L'analyse n'a rien rendu.".to_owned())?;
        Ok((arbre, releve, arretee, racine))
    });
    let (tache, (arbre, releve, arretee, racine)) = aboutir(tache, lue)?;
    let bilan = Bilan {
        numero: NUMERO.fetch_add(1, Ordering::SeqCst) + 1,
        arretee,
        duree_ms: u64::try_from(debut.elapsed().as_millis()).unwrap_or(u64::MAX),
        racine,
        filtres,
    };
    let resume = format!(
        "{}{} : {} dans {} fichiers, en {} s{}",
        travail.nom,
        if filtre.inactif() { "" } else { " (filtré)" },
        taille(bilan.racine.taille),
        milliers(bilan.racine.fichiers.into()),
        bilan.duree_ms.div_ceil(1000),
        if arretee { " (arrêtée avant la fin)" } else { "" },
    );
    *DERNIERE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Analyse {
        arbre: RwLock::new(arbre),
        releve: RwLock::new(releve),
        branche: Mutex::new(None),
        doublons: Mutex::new(None),
        filtre,
        bilan: bilan.clone(),
    }));
    journal::consigner(&etat.dossier, "espace", &resume);
    tache.finir(if arretee { Err(resume) } else { Ok(resume) });
    Ok(bilan)
}

/// Mène l'analyse sur un fil à part et dit où elle en est.
fn suivre(travail: &Travail, filtre: &Filtre, tache: &Tache) -> Result<(Arbre, Releve, bool), String> {
    let compteurs = Compteurs::default();
    let nom: Vec<u16> = travail.nom.encode_utf16().collect();
    let cible = match (travail.groupe, travail.racines.first()) {
        (false, Some(racine)) => Cible::Dossier(racine),
        _ => Cible::Disques {
            nom: &nom,
            racines: &travail.racines,
        },
    };
    let ou_en_est = || {
        let part = travail.a_lire.and_then(|total| avancement(&compteurs, total));
        (part, detail(&compteurs))
    };
    let ((arbre, releve), arretee) = mener(tache, ou_en_est, |arret| {
        analyser(cible, filtre, &compteurs, arret)
    })?;
    Ok((arbre, releve, arretee))
}

/// Mène une lecture sur un fil à part, dit où elle en est, et l'arrête si la personne annule. Rend aussi si elle l'a été.
pub(crate) fn mener<T: Send>(
    tache: &Tache,
    ou_en_est: impl Fn() -> (Option<f64>, String),
    lecture: impl FnOnce(&AtomicBool) -> T + Send,
) -> Result<(T, bool), String> {
    let arret = AtomicBool::new(false);
    let principal = std::thread::current();
    let lu = std::thread::scope(|fils| {
        let fil = fils.spawn(|| {
            let lu = lecture(&arret);
            // Une petite lecture n'attend pas la fin du pas.
            principal.unpark();
            lu
        });
        while !fil.is_finished() {
            if tache.annulee() {
                arret.store(true, Ordering::SeqCst);
            }
            let (part, detail) = ou_en_est();
            tache.avancer(part, &detail);
            std::thread::park_timeout(PAS);
        }
        fil.join()
    })
    .map_err(|_| "La lecture du disque s'est arrêtée sur une erreur.".to_owned())?;
    Ok((lu, arret.into_inner()))
}

/// La part déjà lue de la place prise. Jamais tout à fait 1 avant la fin : ce que Windows réserve ou refuse ne se lit
/// pas, et un fichier à plusieurs noms se compte plusieurs fois.
fn avancement(compteurs: &Compteurs, total: u64) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)]
    let part = |lu: u64| lu as f64 / total as f64;
    (total > 0).then(|| part(compteurs.place.load(Ordering::Relaxed)).min(0.99))
}

fn detail(compteurs: &Compteurs) -> String {
    let lu = |c: &AtomicU64| c.load(Ordering::Relaxed);
    format!(
        "{} fichiers, {}",
        milliers(lu(&compteurs.fichiers)),
        taille(lu(&compteurs.taille))
    )
}

/// Un nombre, ses milliers séparés par une espace insécable.
pub(crate) fn milliers(nombre: u64) -> String {
    let chiffres = nombre.to_string();
    let mut texte = String::with_capacity(chiffres.len() + chiffres.len() / 3);
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            texte.push('\u{a0}');
        }
        texte.push(chiffre);
    }
    texte
}

/// Les sous-dossiers d'un dossier de l'analyse, et une ligne pour les fichiers posés directement dedans. Le sous-dossier
/// `choisi` y est toujours.
#[tauri::command(async)]
pub fn contenu_du_dossier(
    analyse: u32,
    dossier: Id,
    mesure: Mesure,
    tri: Tri,
    choisi: Option<Id>,
) -> Result<Vec<Ligne>, String> {
    consulter(analyse)?
        .arbre()
        .contenu(dossier, mesure, tri, LIGNES_MAX, choisi)
        .ok_or_else(|| INCONNU.to_owned())
}

/// Les fichiers posés directement dans un dossier de l'analyse, relus sur le disque : ils sont tels qu'au clic, avec les
/// mêmes filtres que l'analyse. Celui qui porte le nom `choisi` y est toujours.
#[tauri::command(async)]
pub fn fichiers_du_dossier(
    analyse: u32,
    dossier: Id,
    mesure: Mesure,
    tri: Tri,
    choisi: Option<String>,
) -> Result<Vec<Ligne>, String> {
    let analyse = consulter(analyse)?;
    let chemin = analyse.chemin(dossier)?;
    let mut lignes = Vec::new();
    lire_les_fichiers(&chemin, &mut |e| {
        if !analyse.filtre.garde_le_fichier(&e) {
            return;
        }
        lignes.push(Ligne {
            nom: String::from_utf16_lossy(e.nom),
            taille: e.taille,
            place: e.place,
            fichiers: 1,
            modifie: e.modifie,
            ..Ligne::vide(dossier, GenreDeLigne::Fichier)
        });
    })?;
    trier(&mut lignes, mesure, tri);
    Ok(limiter(lignes, LIGNES_MAX, dossier, |l| {
        choisi.as_ref() == Some(&l.nom)
    }))
}

/// Les blocs de la carte et de l'anneau, pour un dossier de l'analyse.
#[tauri::command(async)]
pub fn carte_du_dossier(analyse: u32, dossier: Id, mesure: Mesure) -> Result<Bloc, String> {
    consulter(analyse)?
        .arbre()
        .carte(dossier, mesure)
        .ok_or_else(|| INCONNU.to_owned())
}

/// Les dossiers traversés de la racine de l'analyse jusqu'à celui-ci.
#[tauri::command(async)]
pub fn fil_du_dossier(analyse: u32, dossier: Id) -> Result<Vec<Etape>, String> {
    consulter(analyse)?
        .arbre()
        .fil(dossier)
        .ok_or_else(|| INCONNU.to_owned())
}

/// Un élément sorti de l'arborescence : un des plus gros fichiers, ou le résultat d'une recherche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trouvaille {
    /// Un dossier ou un fichier.
    pub genre: GenreDeLigne,
    /// Le numéro du dossier lui-même, ou de celui qui contient le fichier.
    pub dossier: Id,
    /// Le chemin, à lire, de ce qui le contient ; vide pour un disque.
    pub chemin: String,
    pub nom: String,
    pub taille: u64,
    pub place: u64,
    pub modifie: i64,
}

/// Les plus gros fichiers relevés par l'analyse, le plus gros d'abord.
#[tauri::command(async)]
pub fn plus_gros_fichiers(analyse: u32) -> Result<Vec<Trouvaille>, String> {
    let analyse = consulter(analyse)?;
    let (arbre, releve) = (analyse.arbre(), analyse.releve());
    let mut gros: Vec<_> = releve.gros().collect();
    gros.sort_unstable_by(|a, b| b.cmp(a));
    Ok(gros
        .into_iter()
        .filter_map(|g| {
            Some(Trouvaille {
                genre: GenreDeLigne::Fichier,
                dossier: g.dossier,
                chemin: String::from_utf16_lossy(&arbre.chemin(g.dossier)?),
                nom: String::from_utf16_lossy(&g.nom),
                taille: g.taille,
                place: g.place,
                modifie: g.modifie,
            })
        })
        .collect())
}

/// Ce qu'une recherche a trouvé, à montrer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recolte {
    /// Les plus lourds d'abord, dix mille au plus.
    pub trouves: Vec<Trouvaille>,
    /// Tout ce qui répond, au-delà de ce qui est montré, et ce que cela pèse sans rien compter deux fois.
    pub nombre: u64,
    pub taille: u64,
    pub place: u64,
    pub illisibles: u64,
    /// Arrêtée avant la fin : il en manque peut-être.
    pub arretee: bool,
}

/// Cherche dans un dossier de l'analyse, ou dans toute l'analyse. Les dossiers se relisent : les fichiers sont tels qu'à
/// la recherche, avec les mêmes filtres que l'analyse. « Annuler » garde ce qui a déjà été trouvé.
#[tauri::command(async)]
pub fn chercher_dans_l_espace(
    app: AppHandle,
    analyse: u32,
    dossier: Id,
    criteres: Criteres,
) -> Result<Recolte, String> {
    let recherche = criteres.preparer()?;
    let analyse = consulter(analyse)?;
    let _seule = reserver()?;
    let arbre = &*analyse.arbre();
    if arbre.ligne(dossier).is_none() {
        return Err(INCONNU.to_owned());
    }
    let tache = taches::commencer(&app, TACHE_RECHERCHE);
    tache.en_grand();
    tache.lecture_seule();
    let suivi = Suivi::default();
    let lue = mener(
        &tache,
        || progres(&suivi),
        |arret| chercher(arbre, dossier, &analyse.filtre, &recherche, &suivi, arret),
    );
    let (tache, (lu, arretee)) = aboutir(tache, lue)?;
    let trouves = lu.trouves.into_iter().map(|t| {
        let (genre, parent) = if t.fichier {
            (GenreDeLigne::Fichier, Some(t.dossier))
        } else {
            (GenreDeLigne::Dossier, arbre.parent(t.dossier))
        };
        let chemin = parent.and_then(|p| arbre.chemin(p)).unwrap_or_default();
        Trouvaille {
            genre,
            dossier: t.dossier,
            chemin: String::from_utf16_lossy(&chemin),
            nom: String::from_utf16_lossy(&t.nom),
            taille: t.taille,
            place: t.place,
            modifie: t.modifie,
        }
    });
    let recolte = Recolte {
        trouves: trouves.collect(),
        nombre: lu.nombre,
        taille: lu.taille,
        place: lu.place,
        illisibles: lu.illisibles,
        arretee,
    };
    let resume = format!("{} trouvés.", milliers(lu.nombre));
    tache.finir(if arretee { Err(resume) } else { Ok(resume) });
    Ok(recolte)
}

fn progres(suivi: &Suivi) -> (Option<f64>, String) {
    let lu = |c: &AtomicU64| c.load(Ordering::Relaxed);
    let (lus, dossiers) = (lu(&suivi.lus), lu(&suivi.dossiers));
    #[allow(clippy::cast_precision_loss)]
    let part = (dossiers > 0).then(|| lus as f64 / dossiers as f64);
    let detail = format!(
        "{} dossiers relus sur {}, {} trouvés",
        milliers(lus),
        milliers(dossiers),
        milliers(lu(&suivi.trouves)),
    );
    (part, detail)
}

/// Ce que pèsent les types de fichiers et les tranches d'âge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repartition {
    pub familles: Vec<Famille>,
    pub ages: Vec<Part>,
}

fn repartir(releve: &Releve, mesure: Mesure) -> Repartition {
    Repartition {
        familles: releve.familles(mesure),
        ages: releve.ages(),
    }
}

/// Les types et l'âge des fichiers de toute l'analyse, ou d'un de ses dossiers. L'analyse ne les garde pas dossier par
/// dossier : celui-ci se relit, avec les mêmes filtres.
#[tauri::command(async)]
pub fn types_et_ages(
    app: AppHandle,
    analyse: u32,
    dossier: Id,
    mesure: Mesure,
) -> Result<Repartition, String> {
    let analyse = consulter(analyse)?;
    if dossier == RACINE {
        return Ok(repartir(&analyse.releve(), mesure));
    }
    let gardee = || analyse.branche.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, releve)) = gardee().as_ref().filter(|(id, _)| *id == dossier) {
        return Ok(repartir(releve, mesure));
    }
    let travail = Travail {
        racines: vec![analyse.chemin(dossier)?],
        groupe: false,
        nom: String::new(),
        a_lire: analyse.arbre().ligne(dossier).map(|l| l.place),
    };
    let _seule = reserver()?;
    let tache = taches::commencer(&app, TACHE_TYPES);
    tache.en_grand();
    tache.lecture_seule();
    let lue = suivre(&travail, &analyse.filtre, &tache);
    let (tache, (_, releve, arretee)) = aboutir(tache, lue)?;
    if arretee {
        let annulee = "Lecture annulée.".to_owned();
        tache.finir(Err(annulee.clone()));
        return Err(annulee);
    }
    let repartition = repartir(&releve, mesure);
    *gardee() = Some((dossier, releve));
    tache.finir(Ok("Dossier relu.".to_owned()));
    Ok(repartition)
}

pub(crate) fn lire_les_fichiers(chemin: &[u16], recevoir: &mut dyn FnMut(Element<'_>)) -> Result<(), String> {
    Lecteur::default()
        .lire(chemin, &mut |e| {
            if e.genre == Genre::Fichier {
                recevoir(e);
            }
        })
        .map_err(|_| {
            "Ce dossier ne s'ouvre pas : il a été retiré, ou Windows en refuse la lecture.".to_owned()
        })
}

/// Montre un dossier de l'analyse, ou un de ses fichiers, sélectionné dans l'Explorateur. Rien ne s'ouvre ni ne se lance.
#[tauri::command(async)]
pub fn montrer_dans_l_explorateur(analyse: u32, dossier: Id, fichier: Option<String>) -> Result<(), String> {
    let analyse = consulter(analyse)?;
    let mut chemin = analyse.chemin(dossier)?;
    if let Some(voulu) = fichier {
        // Le nom vient de la page : seul un fichier vraiment posé dans ce dossier est montré, par son vrai nom.
        let mut trouve = None;
        lire_les_fichiers(&chemin, &mut |e| {
            if trouve.is_none() && String::from_utf16_lossy(e.nom) == voulu {
                trouve = Some(e.nom.to_vec());
            }
        })?;
        let nom = trouve.ok_or_else(|| "Ce fichier n'est plus là.".to_owned())?;
        chemin = dans(&chemin, &nom);
    }
    let argument = argument(&chemin).ok_or_else(|| "L'Explorateur ne peut pas montrer ce nom.".to_owned())?;
    let explorateur = system32()
        .and_then(|d| d.parent().map(|w| w.join("explorer.exe")))
        .ok_or_else(|| "Le dossier de Windows est introuvable.".to_owned())?;
    std::process::Command::new(explorateur)
        .raw_arg(argument)
        .spawn()
        .map(drop)
        .map_err(|_| "L'Explorateur ne s'ouvre pas.".to_owned())
}

/// Ce que l'Explorateur reçoit. `/select` montre l'élément dans son dossier : jamais il ne l'ouvre, même si un programme
/// a pris sa place depuis l'analyse. Un disque n'a pas de dossier au-dessus : il s'ouvre.
fn argument(chemin: &[u16]) -> Option<OsString> {
    // Un guillemet fermerait le chemin avant sa fin. Windows n'en permet pas, mais un disque abîmé peut en montrer un.
    if chemin.contains(&u16::from(b'"')) {
        return None;
    }
    let chemin = OsString::from_wide(chemin);
    let mut argument = OsString::new();
    if chemin.len() <= r"C:\".len() {
        argument.push(chemin);
    } else {
        argument.push("/select,\"");
        argument.push(chemin);
        argument.push("\"");
    }
    Some(argument)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aria_disque::volumes::GenreDeDisque;

    fn disque(chemin: &str, total: u64, libre: u64) -> Disque {
        Disque {
            chemin: chemin.to_owned(),
            nom: String::new(),
            genre: GenreDeDisque::Fixe,
            total,
            libre,
        }
    }

    fn utf16(texte: &str) -> Vec<u16> {
        texte.encode_utf16().collect()
    }

    #[test]
    fn la_demande_de_la_page_se_lit() {
        let lue = |texte: &str| serde_json::from_str::<Demande>(texte);
        assert!(matches!(lue(r#"{"genre":"pc"}"#), Ok(Demande::Pc)));
        assert!(matches!(
            lue(r#"{"genre":"disque","chemin":"C:\\"}"#),
            Ok(Demande::Disque { .. })
        ));
        assert!(matches!(
            lue(r#"{"genre":"dossier","chemin":"D:\\a"}"#),
            Ok(Demande::Dossier { .. })
        ));
        assert!(lue(r#"{"genre":"disque"}"#).is_err());
        assert!(lue(r#"{"genre":"tout"}"#).is_err());
    }

    #[test]
    fn seul_un_disque_du_pc_ou_un_dossier_choisi_s_analyse() {
        let disques = [disque(r"C:\", 100, 40), disque(r"D:\", 50, 10)];
        let refuse = |_: &std::path::Path| false;
        let pc = preparer(&Demande::Pc, &disques, refuse).ok().unwrap();
        assert_eq!((pc.racines.len(), pc.groupe, pc.a_lire), (2, true, Some(100)));
        let demande = |chemin: &str| Demande::Disque {
            chemin: chemin.to_owned(),
        };
        assert_eq!(
            preparer(&demande(r"D:\"), &disques, refuse).ok().unwrap().a_lire,
            Some(40)
        );
        for ailleurs in [r"C:\Windows", r"\\serveur\partage", "", r"E:\"] {
            assert!(
                preparer(&demande(ailleurs), &disques, refuse).is_err(),
                "{ailleurs}"
            );
        }
        let dossier = tempfile::tempdir().unwrap();
        let demande = Demande::Dossier {
            chemin: dossier.path().to_path_buf(),
        };
        assert!(
            preparer(&demande, &disques, refuse).is_err(),
            "dossier jamais choisi"
        );
        let choisi = preparer(&demande, &disques, |_| true).ok().unwrap();
        assert!(!choisi.nom.contains(&*dossier.path().to_string_lossy()));
        assert!(preparer(&Demande::Pc, &[], refuse).is_err());
    }

    #[test]
    fn l_explorateur_montre_un_element_sans_l_ouvrir() {
        let lu = |chemin: &str| argument(&utf16(chemin)).map(|a| a.to_string_lossy().into_owned());
        assert_eq!(
            lu(r"C:\Jeux, et le reste").as_deref(),
            Some(r#"/select,"C:\Jeux, et le reste""#)
        );
        assert_eq!(lu(r"D:\").as_deref(), Some(r"D:\"));
        assert_eq!(
            lu(r#"D:\a",C:\Windows"#),
            None,
            "un guillemet ajouterait un argument"
        );
    }

    #[test]
    fn l_avancement_ne_dit_jamais_fini_avant_la_fin() {
        let compteurs = Compteurs::default();
        compteurs.place.store(50, Ordering::Relaxed);
        assert_eq!(avancement(&compteurs, 100), Some(0.5));
        assert_eq!(avancement(&compteurs, 10), Some(0.99));
        assert_eq!(avancement(&compteurs, 0), None);
    }

    #[test]
    fn les_milliers_se_separent() {
        assert_eq!(milliers(0), "0");
        assert_eq!(milliers(999), "999");
        assert_eq!(milliers(1_234_567), "1\u{a0}234\u{a0}567");
    }

    #[test]
    fn une_analyse_remplacee_ne_se_consulte_plus() {
        assert!(consulter(u32::MAX).is_err());
    }
}
