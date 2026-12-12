//! Le nettoyage côté appli : l'analyse ne touche à rien ; le nettoyage ne supprime que les éléments que la personne a
//! cochés, un à la fois, dans les dossiers que `aria-reglages` autorise. La page ne donne que des genres : les
//! éléments sont relus ici, au moment d'agir.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::SystemTime;

use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_reglages::fichiers;
use aria_reglages::nettoyage::{self, Chemins, Element, Genre, Resultat, analyser, taille};
use aria_reglages::windows_nettoyage::{VraisOutils, chemins_de_ce_pc};
use serde::Serialize;
use tauri::{AppHandle, State};

/// Le plus d'éléments qu'une demande peut porter : il n'y en a que huit.
const GENRES_MAX: usize = 16;

fn chemins() -> Result<Chemins, String> {
    chemins_de_ce_pc()
        .ok_or_else(|| "Windows ne dit pas où sont ses dossiers : rien n'est analysé.".to_owned())
}

/// Ce que la page montre après une analyse.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analyse {
    pub elements: Vec<Element>,
}

/// L'espace récupérable de chaque élément. Lecture seule.
#[tauri::command(async)]
pub fn analyser_le_nettoyage() -> Result<Analyse, String> {
    Ok(Analyse {
        elements: analyser(&chemins()?, SystemTime::now()),
    })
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
    let maintenant = SystemTime::now();
    // Dans l'ordre de la liste, chaque élément une fois, quel que soit l'ordre ou les doublons de la demande.
    let choisis: Vec<Element> = analyser(&chemins, maintenant)
        .into_iter()
        .filter(|e| genres.contains(&e.genre))
        .collect();
    if choisis.is_empty() {
        return Err("Rien à nettoyer parmi ce qui est coché.".to_owned());
    }
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let tache = taches::commencer(&app, "Nettoyage");
    let resultats = nettoyage::nettoyer(
        &chemins,
        &VraisOutils,
        &choisis,
        maintenant,
        &mut |fait, total, texte| {
            #[allow(clippy::cast_precision_loss)]
            tache.avancer(Some(fait as f64 / total.max(1) as f64), texte);
        },
        &|| tache.annulee(),
    );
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
