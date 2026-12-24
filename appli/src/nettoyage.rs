//! Le nettoyage côté appli : l'analyse ne touche à rien ; le nettoyage ne supprime que les éléments que la personne a
//! cochés, un à la fois, dans les dossiers que `aria-reglages` autorise. La page ne donne que des genres : les
//! éléments sont relus ici, au moment d'agir.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::SystemTime;

use aria_coeur::canal::Client;
use aria_coeur::fenetre::taches::Tache;
use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::inventaire::system32;
use aria_reglages::fichiers;
use aria_reglages::nettoyage::{self, Chemins, Element, Genre, Resultat, Statut, analyser, taille};
use aria_reglages::windows_nettoyage::{VraisOutils, chemins_de_ce_pc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::travaux::{self, aboutir, mener};

/// Le plus d'éléments qu'une demande peut porter : il n'y en a que huit.
const GENRES_MAX: usize = 16;

fn chemins() -> Result<Chemins, String> {
    chemins_de_ce_pc()
        .ok_or_else(|| "Windows ne dit pas où sont ses dossiers : rien n'est analysé.".to_owned())
}

fn dossier_de_windows() -> Result<PathBuf, String> {
    system32()
        .and_then(|d| d.parent().map(PathBuf::from))
        .ok_or_else(|| "Le dossier de Windows est introuvable.".to_owned())
}

/// Ce que la page montre après une analyse.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analyse {
    pub elements: Vec<Element>,
}

/// L'espace récupérable de chaque élément. Lecture seule, sans les droits.
#[tauri::command(async)]
pub fn analyser_le_nettoyage(app: AppHandle) -> Result<Analyse, String> {
    let chemins = chemins()?;
    let mut elements = taches::suivre(&app, "Analyse du nettoyage", |tache| {
        tache.en_grand();
        tache.lecture_seule();
        tache.sans_annulation();
        tache.avancer(None, "mesure de la place récupérable");
        Ok(analyser(&chemins, SystemTime::now()))
    })?;
    for e in &mut elements {
        // Les dossiers de Windows ne se mesurent pas sans droits : « rien » n'y veut pas dire vide.
        if matches!(e.genre, Genre::Distribution | Genre::Plantages) && e.octets == Some(0) {
            e.octets = None;
        }
    }
    Ok(Analyse { elements })
}

/// Ce que la page montre après un nettoyage.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    pub resultats: Vec<Resultat>,
    pub liberes: u64,
    pub rapport: Option<String>,
}

/// Nettoie les éléments cochés. Relus ici : l'analyse de la page a pu vieillir.
#[tauri::command(async)]
pub fn nettoyer_le_pc(app: AppHandle, etat: State<'_, Etat>, genres: Vec<Genre>) -> Result<Bilan, String> {
    crate::assistant::libre()?;
    if genres.is_empty() {
        return Err("Rien n'est coché.".to_owned());
    }
    if genres.len() > GENRES_MAX {
        return Err("Demande refusée.".to_owned());
    }
    let chemins = chemins()?;
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let tache = taches::commencer(&app, "Nettoyage");
    tache.en_grand();
    tache.avancer(None, "relecture de ce qui est coché");
    let maintenant = SystemTime::now();
    // Dans l'ordre de la liste, chaque élément une fois, quel que soit l'ordre ou les doublons de la demande.
    let choisis: Vec<Element> = analyser(&chemins, maintenant)
        .into_iter()
        .filter(|e| genres.contains(&e.genre))
        .collect();
    let issue = if choisis.is_empty() {
        Err("Rien à nettoyer parmi ce qui est coché.".to_owned())
    } else {
        nettoyer_les_deux_parts(&app, &chemins, &choisis, maintenant, &tache)
    };
    let (tache, resultats) = aboutir(tache, issue)?;
    let liberes: u64 = resultats.iter().map(|r| r.liberes).sum();
    for r in &resultats {
        let issue = r.erreur.as_deref().unwrap_or("fait");
        journal::consigner(
            &etat.dossier,
            "nettoyage",
            &format!("{} : {} libérés ({issue})", r.titre, taille(r.liberes)),
        );
    }
    let rapport = ecrire_le_rapport(&etat, &resultats);
    let resume = format!("Nettoyage : {} libérés", taille(liberes));
    journal::consigner(&etat.dossier, "nettoyage", &resume);
    tache.finir(Ok(resume));
    Ok(Bilan {
        resultats,
        liberes,
        rapport: rapport.map(|c| c.display().to_string()),
    })
}

/// La part du compte se nettoie ici, sans droits ; celle de Windows par le processus élevé. Un élément qui a les deux
/// ne fait qu'un résultat.
fn nettoyer_les_deux_parts(
    app: &AppHandle,
    chemins: &Chemins,
    choisis: &[Element],
    maintenant: SystemTime,
    tache: &Tache,
) -> Result<Vec<Resultat>, String> {
    let (compte, _) = chemins.separes(&dossier_de_windows()?);
    let du_compte: Vec<Element> = choisis.iter().filter(|e| e.genre.du_compte()).cloned().collect();
    let mut resultats = nettoyage::nettoyer(
        &compte,
        &VraisOutils,
        &du_compte,
        maintenant,
        &mut |fait, total, texte| {
            #[allow(clippy::cast_precision_loss)]
            tache.avancer(Some(fait as f64 / total.max(1) as f64), texte);
        },
        &|| tache.annulee(),
    );
    let de_windows: Vec<Genre> = choisis
        .iter()
        .map(|e| e.genre)
        .filter(|g| g.du_systeme())
        .collect();
    if de_windows.is_empty() || tache.annulee() {
        return Ok(resultats);
    }
    let issue = mener::<Vec<Transmis>>(
        app,
        NETTOYAGE,
        &DemandeDeNettoyage {
            genres: de_windows.clone(),
        },
        &mut |fait, texte| tache.avancer(fait, texte),
        &|| tache.annulee(),
    );
    let transmis = match issue {
        Ok(t) => t,
        // Rien du compte à montrer : l'erreur se dit telle quelle.
        Err(e) if resultats.is_empty() => return Err(e),
        Err(e) => de_windows
            .iter()
            .map(|genre| Transmis::echec(*genre, e.clone()))
            .collect(),
    };
    for t in transmis {
        let Some(titre) = choisis.iter().find(|e| e.genre == t.genre).map(|e| e.titre) else {
            continue;
        };
        match resultats.iter_mut().find(|r| r.genre == t.genre) {
            Some(r) => t.ajouter_a(r),
            None => resultats.push(t.en_resultat(titre)),
        }
    }
    Ok(resultats)
}

/// Un résultat tel que le processus élevé le rend : le titre reste côté interface.
#[derive(Serialize, Deserialize)]
struct Transmis {
    genre: Genre,
    statut: Statut,
    liberes: u64,
    fichiers: u32,
    ignores: u32,
    erreur: Option<String>,
}

impl Transmis {
    fn echec(genre: Genre, erreur: String) -> Self {
        Self {
            genre,
            statut: Statut::Echec,
            liberes: 0,
            fichiers: 0,
            ignores: 0,
            erreur: Some(erreur),
        }
    }

    fn en_resultat(self, titre: &'static str) -> Resultat {
        Resultat {
            genre: self.genre,
            titre,
            statut: self.statut,
            liberes: self.liberes,
            fichiers: self.fichiers,
            ignores: self.ignores,
            erreur: self.erreur,
        }
    }

    /// Réunit la part de Windows à celle du compte.
    fn ajouter_a(self, r: &mut Resultat) {
        if r.statut != self.statut {
            r.statut = Statut::EnPartie;
        }
        r.liberes += self.liberes;
        r.fichiers += self.fichiers;
        r.ignores += self.ignores;
        r.erreur = r.erreur.take().or(self.erreur);
    }
}

pub(crate) const NETTOYAGE: &str = "nettoyage-windows";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemandeDeNettoyage {
    genres: Vec<Genre>,
}

/// Côté processus élevé : la part de Windows seulement, relue ici. Rien du profil n'y entre.
pub(crate) fn nettoyer_windows(_: &Client, donnees: &Value) -> Result<Value, String> {
    let demande = DemandeDeNettoyage::deserialize(donnees).map_err(|_| "Demande illisible.".to_owned())?;
    if demande.genres.is_empty() || demande.genres.len() > GENRES_MAX {
        return Err("Demande refusée.".to_owned());
    }
    let (_, systeme) = chemins()?.separes(&dossier_de_windows()?);
    travaux::lancer(move || {
        let maintenant = SystemTime::now();
        let choisis: Vec<Element> = analyser(&systeme, maintenant)
            .into_iter()
            .filter(|e| e.genre.du_systeme() && demande.genres.contains(&e.genre))
            .collect();
        let transmis: Vec<Transmis> = nettoyage::nettoyer(
            &systeme,
            &VraisOutils,
            &choisis,
            maintenant,
            &mut |fait, total, texte| {
                #[allow(clippy::cast_precision_loss)]
                travaux::avancer(Some(fait as f64 / total.max(1) as f64), texte);
            },
            &travaux::annule,
        )
        .into_iter()
        .map(|r| Transmis {
            genre: r.genre,
            statut: r.statut,
            liberes: r.liberes,
            fichiers: r.fichiers,
            ignores: r.ignores,
            erreur: r.erreur,
        })
        .collect();
        serde_json::to_value(transmis).map_err(|e| e.to_string())
    })
}

/// Le rapport texte, rangé avec les autres dans `Rapports`.
fn ecrire_le_rapport(etat: &Etat, resultats: &[Resultat]) -> Option<PathBuf> {
    let d = aria_pc::diagnostic::maintenant();
    let nom = format!(
        "nettoyage_{:04}-{:02}-{:02}_{:02}{:02}{:02}.txt",
        d.year(),
        u8::from(d.month()),
        d.day(),
        d.hour(),
        d.minute(),
        d.second()
    );
    let quand = format!(
        "{:02}/{:02}/{:04} à {:02}:{:02}:{:02}",
        d.day(),
        u8::from(d.month()),
        d.year(),
        d.hour(),
        d.minute(),
        d.second()
    );
    let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
    let texte = format!("\u{feff}{}", nettoyage::rapport(resultats, &quand, &ordinateur));
    fichiers::reecrire(&etat.dossier.racine().join("Rapports"), &nom, texte.as_bytes()).ok()
}
