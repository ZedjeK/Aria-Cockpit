//! « Mon PC » et « Diagnostic » : l'inventaire du matériel et ses vérifications, gardés en mémoire tant que l'appli
//! tourne.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::diagnostic::{self, Constat, bios::Guide};
use aria_pc::profil::{Demarrage, Profil};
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
    pub constats: Vec<Constat>,
    /// Comment entrer dans le BIOS de cette carte mère.
    pub acces_bios: String,
    /// Windows sait redémarrer droit sur le BIOS (démarrage UEFI).
    pub redemarrage_bios_possible: bool,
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
    let mut profil = match aria_pc::inventaire::collecter() {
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
    let guide = Guide::pour(&profil.carte_mere.fabricant, &mut profil.avertissements);
    let analyse = Arc::new(Analyse {
        quand,
        rubriques: resume::rubriques(&profil, &guide),
        constats: diagnostic::diagnostiquer(&profil, &guide, diagnostic::aujourd_hui()),
        acces_bios: guide.acces(&profil.carte_mere.fabricant),
        redemarrage_bios_possible: profil.micrologiciel.demarrage == Demarrage::Uefi,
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

/// Redémarre le PC dans 10 secondes, droit sur le BIOS. L'appli ne modifie jamais le BIOS : elle y mène seulement.
/// La confirmation se demande dans l'interface.
#[tauri::command(async)]
pub fn redemarrer_dans_le_bios(etat: State<'_, Etat>) -> Result<(), String> {
    let programme = aria_pc::inventaire::system32()
        .map(|d| d.join("shutdown.exe"))
        .ok_or("Le dossier de Windows est introuvable.")?;
    let issue = std::process::Command::new(programme)
        .args(["/r", "/fw", "/t", "10"])
        .output();
    let raison = match issue {
        Ok(sortie) if sortie.status.success() => {
            journal::consigner(&etat.dossier, "bios", "redémarrage vers le BIOS demandé");
            return Ok(());
        }
        Ok(sortie) => format!("Windows a refusé (code {}).", sortie.status.code().unwrap_or(-1)),
        Err(e) => format!("Windows n'a pas pu être appelé : {e}."),
    };
    journal::consigner(
        &etat.dossier,
        "bios",
        &format!("redémarrage vers le BIOS : {raison}"),
    );
    Err(format!(
        "Redémarrage vers le BIOS impossible : {raison} Redémarre le PC et utilise la touche indiquée."
    ))
}
