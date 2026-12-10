//! « Mon PC » : l'inventaire du matériel, gardé en mémoire tant que l'appli tourne.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::profil::Profil;
use aria_pc::resume::{self, Rubrique};
use serde::Serialize;
use tauri::{AppHandle, State};

/// Un inventaire et ce qu'on en montre.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analyse {
    /// Millisecondes depuis 1970.
    pub quand: u64,
    pub rubriques: Vec<Rubrique>,
    pub profil: Profil,
}

/// La dernière analyse : la page, le diagnostic et la fiche parlent du même état du PC.
static DERNIERE: Mutex<Option<Arc<Analyse>>> = Mutex::new(None);

fn derniere() -> Option<Arc<Analyse>> {
    DERNIERE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Rend la dernière analyse, ou en fait une. `relancer` en impose une neuve.
pub(crate) fn analyse(app: &AppHandle, etat: &Etat, relancer: bool) -> Result<Arc<Analyse>, String> {
    if !relancer && let Some(analyse) = derniere() {
        return Ok(analyse);
    }
    let tache = taches::commencer(app, "Analyse du PC");
    tache.avancer(None, "lecture du matériel et de Windows");
    let profil = match aria_pc::inventaire::collecter() {
        Ok(profil) => profil,
        Err(raison) => {
            tache.finir(Err(raison.clone()));
            return Err(raison);
        }
    };
    let quand = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0);
    let analyse = Arc::new(Analyse {
        quand,
        rubriques: resume::rubriques(&profil),
        profil,
    });
    *DERNIERE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&analyse));
    let bilan = format!(
        "analyse du PC : {} avertissement(s) de détection",
        analyse.profil.avertissements.len()
    );
    journal::consigner(&etat.dossier, "analyse", &bilan);
    tache.finir(Ok(bilan));
    Ok(analyse)
}

/// La photographie du PC, en lecture seule.
// Sur un fil à part : les requêtes prennent quelques secondes.
#[tauri::command(async)]
pub fn analyser_pc(app: AppHandle, etat: State<'_, Etat>, relancer: bool) -> Result<Arc<Analyse>, String> {
    analyse(&app, &etat, relancer)
}
