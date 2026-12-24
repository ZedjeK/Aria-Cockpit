//! « Mon PC » et « Diagnostic » : l'inventaire du matériel et ses vérifications, gardés en mémoire tant que l'appli
//! tourne.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::diagnostic::{self, Constat, bios::Guide};
use aria_pc::fiche::{self, Entree, Masque};
use aria_pc::nvml::{Carte, Nvml};
use aria_pc::profil::{Demarrage, Profil};
use aria_pc::resume::{self, Rubrique};
use aria_pc::telemetrie::{self, Mesure};
use aria_reglages::fichiers;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::droits::{BIOS, demander, lancer_pour_la_limite, limite_elevee};
use crate::suivi;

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
    let lu = suivi::rappeler(
        &tache,
        "lecture du matériel et de Windows",
        aria_pc::inventaire::collecter,
    );
    let mut profil = match lu {
        Ok(profil) => profil,
        Err(raison) => {
            tache.finir(Err(raison.clone()));
            return Err(raison);
        }
    };
    // Chez Dell et HP, la limite de charge ne se lit qu'avec les droits : on la demande au processus élevé s'il tourne
    // déjà, sans jamais le lancer depuis une lecture.
    if let Some(fabricant) = aria_pc::charge::a_lire(&profil)
        && !crate::console::eleve()
    {
        match limite_elevee(app) {
            Ok(limite) => profil.limite_de_charge = limite,
            Err(_) => profil.limite_a_lire = Some(fabricant),
        }
    }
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

/// Lit la limite de charge du BIOS avec les droits (accord de Windows), puis refait l'analyse qui la montre.
#[tauri::command(async)]
pub fn lire_la_limite_de_charge(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    lancer_pour_la_limite(&app)?;
    analyse(&app, &etat, true).map(|_| ())
}

/// Redémarre le PC dans 10 secondes, droit sur le BIOS. Rien n'y est écrit ici : l'appli y mène seulement.
/// La confirmation se demande dans l'interface.
#[tauri::command(async)]
pub fn redemarrer_dans_le_bios(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    match demander::<()>(&app, BIOS, &()) {
        Ok(()) => {
            journal::consigner(&etat.dossier, "bios", "redémarrage vers le BIOS demandé");
            Ok(())
        }
        Err(e) => {
            journal::consigner(&etat.dossier, "bios", &format!("redémarrage vers le BIOS : {e}"));
            Err(format!(
                "Redémarrage vers le BIOS impossible : {e} Redémarre le PC et utilise la touche indiquée."
            ))
        }
    }
}

/// La carte lue en direct, ouverte une fois ; `None` sans pilote NVIDIA.
static CARTE: OnceLock<Option<(Nvml, Carte)>> = OnceLock::new();

/// Les mesures de la carte graphique à cet instant ; vide sans carte NVIDIA.
#[tauri::command(async)]
pub fn mesurer_la_carte() -> Vec<Mesure> {
    CARTE
        .get_or_init(|| {
            let nvml = Nvml::ouvrir()?;
            let carte = nvml.carte(0)?;
            Some((nvml, carte))
        })
        .as_ref()
        .map(|(nvml, carte)| telemetrie::decrire(&nvml.relever(*carte)))
        .unwrap_or_default()
}

/// Les noms à masquer : ceux du PC, du compte et du dossier de profil.
fn masque() -> Masque {
    let variable = |nom: &str| std::env::var(nom).unwrap_or_default();
    let profil = PathBuf::from(variable("USERPROFILE"))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Masque {
        pc: variable("COMPUTERNAME"),
        utilisateurs: vec![profil, variable("USERNAME")],
    }
}

/// Ouvre la fiche avec le navigateur de l'utilisateur, sans les droits de l'appli : c'est l'Explorateur, déjà ouvert
/// sans eux, qui la lance.
pub fn montrer(chemin: &Path) -> bool {
    aria_pc::inventaire::system32()
        .and_then(|d| d.parent().map(|windows| windows.join("explorer.exe")))
        .is_some_and(|explorateur| {
            std::process::Command::new(explorateur)
                .arg(chemin)
                .spawn()
                .is_ok()
        })
}

/// Écrit la fiche HTML du PC et l'ouvre. Rend son chemin.
#[tauri::command(async)]
pub fn exporter_la_fiche(app: AppHandle, etat: State<'_, Etat>, masquer: bool) -> Result<String, String> {
    let analyse = analyse(&app, &etat, false)?;
    let profil = &analyse.profil;
    let maintenant = diagnostic::maintenant();
    let quand = format!(
        "{:02}/{:02}/{} à {:02}:{:02}",
        maintenant.day(),
        u8::from(maintenant.month()),
        maintenant.year(),
        maintenant.hour(),
        maintenant.minute()
    );
    let masque = masquer.then(masque);
    let titre = match &masque {
        Some(_) => format!("{} {}", profil.machine.fabricant, profil.machine.modele),
        None => std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Mon PC".to_owned()),
    };
    let graphique = profil
        .carte_nvidia()
        .or_else(|| profil.cartes.first())
        .map_or("carte graphique inconnue", |c| c.nom.as_str());
    let sous_titre = format!(
        "{} {} · {} · {graphique}",
        profil.systeme.nom, profil.systeme.version_affichee, profil.processeur.nom
    );
    let html = fiche::ecrire(&Entree {
        quand: &quand,
        version: env!("CARGO_PKG_VERSION"),
        titre: titre.trim(),
        sous_titre: &sous_titre,
        rubriques: &analyse.rubriques,
        peripheriques: &profil.peripheriques,
        constats: &analyse.constats,
        acces_bios: &analyse.acces_bios,
        masque: masque.as_ref(),
    });
    let nom = format!(
        "fiche-pc_{:04}-{:02}-{:02}_{:02}{:02}{:02}.html",
        maintenant.year(),
        u8::from(maintenant.month()),
        maintenant.day(),
        maintenant.hour(),
        maintenant.minute(),
        maintenant.second()
    );
    // Jamais à travers un lien ni par-dessus un fichier : l'appli tourne en administrateur.
    let rapports = etat.dossier.racine().join("Rapports");
    let chemin = fichiers::ecrire_neuf(&rapports, &nom, html.as_bytes())?;
    journal::consigner(
        &etat.dossier,
        "fiche",
        &format!("fiche du PC écrite : Rapports\\{nom}"),
    );
    if !montrer(&chemin) {
        return Err(format!("Fiche écrite, mais non ouverte : {}", chemin.display()));
    }
    Ok(chemin.display().to_string())
}
