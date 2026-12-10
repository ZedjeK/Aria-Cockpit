//! « Mon PC » et « Diagnostic » : l'inventaire du matériel et ses vérifications, gardés en mémoire tant que l'appli
//! tourne.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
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

/// Ouvre un lien sans le suivre : `FILE_FLAG_OPEN_REPARSE_POINT`.
const SANS_SUIVRE_LES_LIENS: u32 = 0x0020_0000;

/// Écrit la fiche dans `Rapports`, sans jamais suivre un lien ni remplacer un fichier : l'appli tourne en
/// administrateur dans un dossier que tout programme de l'utilisateur peut préparer.
fn enregistrer(dossier: &Path, nom: &str, contenu: &str) -> Result<PathBuf, String> {
    let rapports = dossier.join("Rapports");
    fs::create_dir_all(&rapports)
        .map_err(|e| format!("Création de {} impossible : {e}", rapports.display()))?;
    // Un lien ou une jonction à la place du dossier enverrait la fiche ailleurs.
    if fs::symlink_metadata(&rapports).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!(
            "{} est un lien : la fiche n'a pas été écrite.",
            rapports.display()
        ));
    }
    let chemin = rapports.join(nom);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(SANS_SUIVRE_LES_LIENS)
        .open(&chemin)
        .and_then(|mut f| f.write_all(contenu.as_bytes()))
        .map_err(|e| format!("Écriture de {} impossible : {e}", chemin.display()))?;
    Ok(chemin)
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
fn montrer(chemin: &Path) -> bool {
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
    let chemin = enregistrer(etat.dossier.racine(), &nom, &html)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fiche_s_ecrit_dans_rapports_sans_rien_remplacer() {
        let dossier = tempfile::tempdir().unwrap();
        let chemin = enregistrer(dossier.path(), "fiche.html", "un").unwrap();
        assert_eq!(fs::read_to_string(&chemin).unwrap(), "un");
        assert!(enregistrer(dossier.path(), "fiche.html", "deux").is_err());
        assert_eq!(fs::read_to_string(&chemin).unwrap(), "un");
    }

    #[test]
    fn une_jonction_a_la_place_du_dossier_est_refusee() {
        let dossier = tempfile::tempdir().unwrap();
        let ailleurs = tempfile::tempdir().unwrap();
        let jonction = dossier.path().join("Rapports");
        // Une jonction se crée sans droits particuliers, contrairement à un lien symbolique.
        let cree = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&jonction)
            .arg(ailleurs.path())
            .output()
            .unwrap();
        assert!(cree.status.success());
        let refus = enregistrer(dossier.path(), "fiche.html", "un");
        assert!(refus.is_err_and(|e| e.contains("est un lien")));
        assert!(!ailleurs.path().join("fiche.html").exists());
    }
}
