//! Les doublons côté appli : cherche les fichiers identiques d'une analyse, sans les droits administrateur, et veille à
//! ce qu'une copie reste quand les autres partent à la corbeille (menage.rs).
//!
//! La page ne reçoit que de quoi montrer. Les groupes restent ici : c'est sur eux, pas sur ce que la page a coché, que se
//! juge la dernière copie. Celle qui reste est relue en entier, puis tenue ouverte pendant que les autres partent.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use aria_coeur::fenetre::{Etat, taches};
use aria_disque::arbre::{Arbre, GenreDeLigne, Id};
use aria_disque::doublons::{
    Copie, Demande, Ecart, Empreinte, Garde, Groupe, Marque, Resultat, Suivi,
    chercher_les_doublons as chercher, marque,
};
use aria_reglages::nettoyage::taille;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::espace::{Analyse, INCONNU, Trouvaille, consulter, mener, milliers, reserver};
use crate::menage::{Pret, chemin_de, dans, en_u64};
use crate::protege::Zones;
use crate::travaux::aboutir;

/// Le nom de la tâche (`TACHE_DOUBLONS`, dans espace.ts).
const TACHE: &str = "Recherche de doublons";

/// Le plus de copies que la page reçoit : autant qu'un aperçu en accepte. Les groupes au-delà sont comptés.
const COPIES_MAX: usize = 10_000;

/// Une copie, à montrer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopieMontree {
    #[serde(flatten)]
    fichier: Trouvaille,
    /// Pourquoi elle ne peut pas partir ; rien si elle le peut.
    protegee: Option<&'static str>,
}

/// Des fichiers identiques, à montrer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupeMontre {
    /// Le SHA-256, en hexadécimal.
    empreinte: String,
    /// Ce que pèse une copie.
    poids: u64,
    /// Ce qui se récupère en n'en gardant qu'une.
    taille: u64,
    place: u64,
    /// Combien il y en a, montrées ou non.
    nombre: usize,
    /// La plus ancienne d'abord.
    copies: Vec<CopieMontree>,
}

/// Ce qu'une recherche a trouvé, à montrer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Doublons {
    /// Ceux qui rendent le plus de place d'abord.
    groupes: Vec<GroupeMontre>,
    /// Combien de groupes, montrés ou non, et ce qui s'y récupère en tout.
    nombre: usize,
    en_trop: u64,
    taille: u64,
    place: u64,
    illisibles: u64,
    en_ligne: u64,
    /// Arrêtée avant la fin : rien n'est annoncé, rien n'étant sûr.
    arretee: bool,
}

/// Cherche les fichiers identiques dans un dossier de l'analyse, ou dans toute l'analyse. Lecture seule. « Annuler »
/// n'annonce rien, et laisse les groupes d'avant protégés.
#[tauri::command(async)]
pub fn chercher_les_doublons(
    app: AppHandle,
    etat: State<'_, Etat>,
    analyse: u32,
    dossier: Id,
    taille_min: u64,
) -> Result<Doublons, String> {
    let analyse = consulter(analyse)?;
    let _seule = reserver()?;
    let zones = Zones::du_pc(etat.dossier.racine())?;
    if analyse.arbre().ligne(dossier).is_none() {
        return Err(INCONNU.to_owned());
    }
    let tache = taches::commencer(&app, TACHE);
    tache.en_grand();
    tache.lecture_seule();
    let suivi = Suivi::default();
    let lue = mener(
        &tache,
        || progres(&suivi),
        |arret| {
            let demande = Demande {
                dossier,
                taille_min,
                filtre: analyse.filtre(),
                proteger: &|chemin, noms| proteges(&zones, chemin, noms),
            };
            chercher(&analyse.arbre(), &demande, &suivi, arret)
        },
    );
    let (tache, (trouves, arretee)) = aboutir(tache, lue)?;
    if arretee {
        tache.finir(Err("Arrêtée avant la fin.".to_owned()));
        return Ok(Doublons {
            arretee,
            ..Doublons::default()
        });
    }
    let montres = montrer(&analyse.arbre(), &trouves);
    *analyse.doublons() = Some(trouves);
    tache.finir(Ok(match montres.nombre {
        0 => "Aucun doublon.".to_owned(),
        n => format!(
            "{} groupes, {} en trop.",
            milliers(en_u64(n)),
            taille(montres.taille)
        ),
    }));
    Ok(montres)
}

/// Les doublons de la dernière recherche, sans ce qui est parti depuis ; rien si elle n'a pas eu lieu.
#[tauri::command(async)]
pub fn doublons_de_l_espace(analyse: u32) -> Result<Option<Doublons>, String> {
    let analyse = consulter(analyse)?;
    let doublons = analyse.doublons();
    Ok(doublons.as_ref().map(|d| montrer(&analyse.arbre(), d)))
}

fn progres(suivi: &Suivi) -> (Option<f64>, String) {
    let (faits, total) = (
        suivi.faits.load(Ordering::Relaxed),
        suivi.total.load(Ordering::Relaxed),
    );
    #[allow(clippy::cast_precision_loss)]
    let part = (total > 0).then(|| (faits as f64 / total as f64).min(1.0));
    let detail = match suivi.passe.load(Ordering::Relaxed) {
        0 => format!(
            "Étape 1 sur 3, les tailles : {} dossiers relus sur {}, {} fichiers retenus",
            milliers(faits),
            milliers(total),
            milliers(suivi.candidats.load(Ordering::Relaxed)),
        ),
        1 => format!(
            "Étape 2 sur 3, le début et la fin : {} lus sur {}",
            taille(faits),
            taille(total)
        ),
        _ => format!(
            "Étape 3 sur 3, tout le contenu : {} lus sur {}",
            taille(faits),
            taille(total)
        ),
    };
    (part, detail)
}

/// Pourquoi chacun de ces fichiers reste, jugé sur son vrai chemin. Un dossier dont Windows ne dit pas le vrai chemin
/// est tenu pour protégé.
fn proteges(zones: &Zones, dossier: &[u16], noms: &[&[u16]]) -> Vec<Option<&'static str>> {
    match fs::canonicalize(chemin_de(dossier)) {
        Ok(reel) => noms
            .iter()
            .map(|nom| zones.raison(&reel.join(chemin_de(nom))))
            .collect(),
        Err(_) => vec![Some("son dossier ne se lit pas"); noms.len()],
    }
}

fn montrer(arbre: &Arbre, doublons: &Resultat) -> Doublons {
    let mut montres = Doublons {
        nombre: doublons.groupes.len(),
        illisibles: doublons.illisibles,
        en_ligne: doublons.en_ligne,
        ..Doublons::default()
    };
    let mut reste = COPIES_MAX;
    for groupe in &doublons.groupes {
        let (recuperable, place) = groupe.recuperable();
        montres.taille = montres.taille.saturating_add(recuperable);
        montres.place = montres.place.saturating_add(place);
        montres.en_trop += recuperable.checked_div(groupe.taille).unwrap_or(0);
        if reste < 2 {
            continue;
        }
        let copies: Vec<_> = groupe
            .copies
            .iter()
            .take(reste)
            .filter_map(|c| montrer_la_copie(arbre, groupe, c))
            .collect();
        reste -= groupe.copies.len().min(reste);
        montres.groupes.push(GroupeMontre {
            empreinte: en_hexadecimal(&groupe.empreinte),
            poids: groupe.taille,
            taille: recuperable,
            place,
            nombre: groupe.copies.len(),
            copies,
        });
    }
    montres
}

fn montrer_la_copie(arbre: &Arbre, groupe: &Groupe, copie: &Copie) -> Option<CopieMontree> {
    Some(CopieMontree {
        fichier: Trouvaille {
            genre: GenreDeLigne::Fichier,
            dossier: copie.dossier,
            chemin: String::from_utf16_lossy(&arbre.chemin(copie.dossier)?),
            nom: String::from_utf16_lossy(&copie.nom),
            taille: groupe.taille,
            place: copie.place,
            modifie: copie.modifie,
        },
        protegee: copie.protegee,
    })
}

fn en_hexadecimal(empreinte: &Empreinte) -> String {
    empreinte
        .iter()
        .fold(String::with_capacity(64), |mut texte, octet| {
            // Écrire dans un texte n'échoue pas.
            let _ = write!(texte, "{octet:02x}");
            texte
        })
}

pub(crate) const DERNIERE: &str = "c'est la dernière copie de ce fichier : une au moins reste";
pub(crate) const CHANGEE: &str = "il a changé depuis la recherche de doublons : relance-la";
/// Au moment d'agir, aucune autre copie n'a pu être relue.
pub(crate) const SEULE: &str = "l'autre copie n'est plus là, a changé ou ne se lit pas : celle-ci reste";

/// Un doublon qui part, et les copies qui restent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Double {
    /// Le même pour toutes les copies d'un groupe.
    pub(crate) numero: usize,
    empreinte: Empreinte,
    /// Ce qui part, tel que la recherche l'a lu, par son chemin.
    partantes: HashMap<Vec<u16>, Marque>,
    restantes: Vec<(Vec<u16>, Copie)>,
}

/// Une copie qui reste a-t-elle été relue ?
pub(crate) enum Tenue {
    Oui(Garde),
    Non,
    Annulee,
}

impl Double {
    /// Ce fichier est-il toujours celui de la recherche ? Un autre contenu n'aurait plus de copie.
    pub(crate) fn inchange(&self, chemin: &[u16]) -> Result<(), String> {
        let attendue = self.partantes.get(chemin);
        if attendue.is_some() && marque(chemin).ok().as_ref() == attendue {
            Ok(())
        } else {
            Err(CHANGEE.to_owned())
        }
    }

    /// Relit une des copies qui restent, et la tient ouverte.
    pub(crate) fn tenir(&self, suivre: &mut dyn FnMut(u64) -> bool) -> Tenue {
        for (chemin, copie) in &self.restantes {
            match Garde::tenir(chemin, copie, &self.empreinte, suivre) {
                Ok(garde) => return Tenue::Oui(garde),
                Err(Ecart::Arrete) => return Tenue::Annulee,
                Err(_) => {}
            }
        }
        Tenue::Non
    }
}

/// Ce qui part encore, et ce qui reste avec sa raison.
pub(crate) struct Tri {
    pub(crate) prets: Vec<Pret>,
    pub(crate) gardes: Vec<(Vec<u16>, &'static str)>,
}

/// Parmi ce qui est prêt à partir, retient une copie de chaque doublon connu s'il n'en resterait aucune. `part` dit si un
/// dossier part. Un dossier choisi part, lui, avec tout ce qu'il contient.
pub(crate) fn garder_une_copie(analyse: &Analyse, prets: Vec<Pret>, part: impl Fn(Id) -> bool) -> Tri {
    let doublons = analyse.doublons();
    let groupes = doublons
        .as_ref()
        .map(|d| d.groupes.as_slice())
        .unwrap_or_default();
    let choisies: HashMap<(Id, Vec<u16>), usize> = prets
        .iter()
        .enumerate()
        .filter_map(|(rang, p)| Some(((p.dossier, p.fichier.clone()?), rang)))
        .collect();
    let mut prets: Vec<Option<Pret>> = prets.into_iter().map(Some).collect();
    let mut gardes = Vec::new();
    let est_la = |(chemin, copie): &(Vec<u16>, Copie)| marque(chemin).ok() == Some(copie.marque);
    for (numero, groupe) in groupes.iter().enumerate() {
        let (mut partantes, mut restantes) = (Vec::new(), Vec::new());
        for copie in &groupe.copies {
            let Ok(dossier) = analyse.chemin(copie.dossier) else {
                continue;
            };
            let rang = choisies.get(&(copie.dossier, copie.nom.to_vec()));
            let copie = (dans(&dossier, &copie.nom), copie.clone());
            match rang {
                Some(rang) if est_la(&copie) => partantes.push((*rang, copie)),
                Some(rang) => {
                    prets.get_mut(*rang).and_then(Option::take);
                    gardes.push((copie.0, CHANGEE));
                }
                None if part(copie.1.dossier) => {}
                None => restantes.push(copie),
            }
        }
        if partantes.is_empty() {
            continue;
        }
        if !restantes.iter().any(est_la) {
            let (rang, copie) = partantes.remove(0);
            prets.get_mut(rang).and_then(Option::take);
            gardes.push((copie.0.clone(), DERNIERE));
            restantes.insert(0, copie);
        }
        let rangs: Vec<usize> = partantes.iter().map(|(rang, _)| *rang).collect();
        let double = Arc::new(Double {
            numero,
            empreinte: groupe.empreinte,
            partantes: partantes
                .into_iter()
                .map(|(_, (chemin, c))| (chemin, c.marque))
                .collect(),
            restantes,
        });
        for rang in rangs {
            if let Some(Some(pret)) = prets.get_mut(rang) {
                pret.double = Some(Arc::clone(&double));
            }
        }
    }
    Tri {
        prets: prets.into_iter().flatten().collect(),
        gardes,
    }
}

/// Retire des groupes ce qui est parti ; un fichier resté seul n'a plus de double.
pub(crate) fn oublier(analyse: &Analyse, parti: impl Fn(Id, &[u16]) -> bool) {
    let mut doublons = analyse.doublons();
    let Some(doublons) = doublons.as_mut() else {
        return;
    };
    let arbre = analyse.arbre();
    for groupe in &mut doublons.groupes {
        groupe
            .copies
            .retain(|c| !parti(c.dossier, &c.nom) && arbre.chemin(c.dossier).is_some());
    }
    doublons
        .groupes
        .retain(|g| g.copies.len() > 1 && g.copies.iter().any(|c| c.protegee.is_none()));
}
