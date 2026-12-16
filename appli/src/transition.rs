//! La fin de la mise à jour faite par la 0.30 (C#) : elle remplace l'exe et ses fichiers à leur place et le relance,
//! sans `fichiers.txt` ni `BUILDINFO.txt`, que le socle lit pour savoir que l'appli est installée. Son zip porte un
//! `Aria-Bench.exe` témoin (tools\transition-030.ps1), que la 0.30 exige : quand il est là, on écrit ces deux fichiers,
//! puis on le retire. Rien d'autre n'est touché, et un vrai `Aria-Bench.exe` n'est jamais supprimé.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use aria_reglages::windows_tache_0_30 as ancienne;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Wry};

use crate::droits::{DEMARRAGE, DemandeDeDemarrage, LIMITE_0_30, demander};

/// Le début du témoin : le même texte que dans tools\transition-030.ps1.
const TEMOIN: &str = "Aria Cockpit : fichier de transition depuis la 0.30";
const TEMOIN_TAILLE_MAX: u64 = 1024;
const BANC: &str = "Aria-Bench.exe";
const EXE: &str = "Aria-Cockpit.exe";
/// Les fichiers qu'une 0.30 a pu poser et que la liste peut garder.
const AUTRES: [&str; 2] = ["LICENSE", "THIRD-PARTY-NOTICES.txt"];
const ANCIENS: [&str; 2] = ["Aria-Cockpit.exe.ancien", "Aria-Bench.exe.ancien"];

/// Vrai si `chemin` est le témoin, et lui seul : un petit fichier ordinaire qui commence par le bon texte.
fn est_le_temoin(chemin: &Path) -> bool {
    let ordinaire = fs::symlink_metadata(chemin).is_ok_and(|m| m.is_file() && m.len() <= TEMOIN_TAILLE_MAX);
    if !ordinaire {
        return false;
    }
    let mut texte = String::new();
    fs::File::open(chemin)
        .and_then(|f| f.take(TEMOIN_TAILLE_MAX).read_to_string(&mut texte))
        .is_ok_and(|_| texte.starts_with(TEMOIN))
}

/// Écrit un fichier neuf : ce qui porte déjà ce nom est retiré (un lien, lui-même et non sa cible), jamais suivi.
/// Lancée par la 0.30, l'appli a ses droits : elle n'écrit à travers aucun lien posé là.
fn ecrire_neuf(chemin: &Path, texte: &str) -> std::io::Result<()> {
    match fs::remove_file(chemin) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut fichier = fs::OpenOptions::new().write(true).create_new(true).open(chemin)?;
    fichier.write_all(texte.as_bytes())
}

/// Termine la transition dans le dossier de l'exe. Sans témoin, ne fait rien.
fn finir_dans(dossier: &Path, version: &str) -> std::io::Result<bool> {
    let temoin = dossier.join(BANC);
    if !est_le_temoin(&temoin) || !dossier.join(EXE).is_file() {
        return Ok(false);
    }
    let liste = dossier.join("fichiers.txt");
    if !liste.exists() {
        ecrire_neuf(
            &dossier.join("BUILDINFO.txt"),
            &format!("Aria-Cockpit {version}\n"),
        )?;
        let mut noms = vec![EXE, "BUILDINFO.txt"];
        noms.extend(AUTRES.iter().copied().filter(|n| dossier.join(n).is_file()));
        ecrire_neuf(&liste, &format!("{}\n", noms.join("\n")))?;
    }
    fs::remove_file(&temoin)?;
    // Les fichiers que la 0.30 a mis de côté et qu'elle aurait retirés à son lancement suivant. L'ancien exe peut
    // encore tourner une seconde : il partira alors avec la désinstallation.
    for ancien in ANCIENS {
        let _ = fs::remove_file(dossier.join(ancien));
    }
    Ok(true)
}

/// Au démarrage de la fenêtre : si la 0.30 vient de poser cette version, la finir. Un échec (dossier en lecture seule)
/// n'empêche pas l'appli de s'ouvrir.
pub fn finir() {
    let dossier = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    if let Some(dossier) = dossier {
        let _ = finir_dans(&dossier, env!("CARGO_PKG_VERSION"));
    }
}

/// Le dossier d'installation de la 0.31 dans Program Files : le nom de l'exe.
const DOSSIER: &str = "Aria-Cockpit";

const QUESTION: &str = "La version 0.30 démarre encore avec Windows : elle reviendrait à chaque ouverture de session.\n\n\
Veux-tu que la nouvelle version démarre avec Windows à sa place ?\n\n\
Oui : la nouvelle version prend sa place.\n\
Non : Aria Cockpit ne démarre plus avec Windows.\n\n\
Windows peut demander ton accord. Dans les deux cas, si l'icône de l'ancienne version est encore près de l'horloge, \
quitte-la.";

/// Dans le dossier de données : la tâche « Limite de charge » de la 0.30 est gardée, sur ta réponse.
const LIMITE_GARDEE: &str = "limite-0.30-gardee";

const QUESTION_LIMITE: &str = "La version 0.30 repose encore la limite de charge de la batterie à chaque ouverture de \
session, avec son ancien programme et les droits administrateur.\n\n\
Veux-tu désactiver cette tâche ?\n\n\
Oui : l'ancien programme ne se lance plus, et sa limite n'est plus reposée. Windows te demande ton accord.\n\
Non : la tâche reste, et la question ne reviendra pas.";

fn limite_gardee(donnees: &Path) -> bool {
    donnees.join(LIMITE_GARDEE).is_file()
}

/// Sans effet si le dossier ne s'écrit pas : la question reviendra.
fn garder_la_limite(donnees: &Path) {
    let _ = ecrire_neuf(
        &donnees.join(LIMITE_GARDEE),
        "Tâche « Limite de charge » de la 0.30 gardée.\n",
    );
}

/// La 0.30 a laissé des tâches qui lancent toujours son ancien exe : à l'ouverture de la fenêtre, demande quoi en
/// faire. Un greffon, parce que la réponse passe par le processus élevé.
pub fn greffon() -> TauriPlugin<Wry> {
    Builder::new("reprise-0-30")
        .setup(|app, _| {
            // Un lancement à la main seulement : jamais à l'ouverture de session ni pour quitter.
            if std::env::args().len() == 1 {
                let app = app.clone();
                std::thread::spawn(move || reprendre_les_taches(&app));
            }
            Ok(())
        })
        .build()
}

/// Rien n'est changé sans réponse, et seul l'exe installé pose les questions, l'une après l'autre.
fn reprendre_les_taches(app: &AppHandle) {
    let Ok(exe) = aria_reglages::windows_gpu::exe_installe() else {
        return;
    };
    if !exe.parent().is_some_and(|d| d.ends_with(DOSSIER)) {
        return;
    }
    if ancienne::existe() {
        reprendre_le_demarrage(app, &exe);
    }
    if let Some(donnees) = crate::deverrouillage::dossier_de_donnees()
        && !limite_gardee(&donnees)
        && ancienne::limite_active()
    {
        reprendre_la_limite(app, &donnees);
    }
}

fn reprendre_la_limite(app: &AppHandle, donnees: &Path) {
    if !boite(QUESTION_LIMITE, true) {
        garder_la_limite(donnees);
    } else if let Err(raison) = demander::<()>(app, LIMITE_0_30, &()) {
        boite(
            &format!("La tâche de la 0.30 n'a pas pu être désactivée : {raison}"),
            false,
        );
    }
}

fn reprendre_le_demarrage(app: &AppHandle, exe: &Path) {
    let demarrer = boite(QUESTION, true);
    // La tâche élevée par le processus élevé ; l'entrée de l'appli, dans le compte, par l'interface.
    let bilan = demander::<()>(app, DEMARRAGE, &DemandeDeDemarrage { demarrer }).and_then(|()| {
        if demarrer {
            aria_coeur::demarrage::windows::inscrire(exe).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    });
    if let Err(raison) = bilan {
        boite(
            &format!("Le démarrage avec Windows n'a pas pu être changé : {raison}"),
            false,
        );
    }
}

/// Une boîte de Windows : « Oui ou Non », ou un simple avertissement.
#[allow(unsafe_code)]
pub(crate) fn boite(texte: &str, oui_non: bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
    };
    use windows::core::{HSTRING, w};

    let style = MB_SETFOREGROUND
        | if oui_non {
            MB_YESNO | MB_ICONQUESTION
        } else {
            MB_OK | MB_ICONWARNING
        };
    // SAFETY : les deux textes vivent le temps de l'appel, sans fenêtre parente.
    let reponse = unsafe { MessageBoxW(None, &HSTRING::from(texte), w!("Aria Cockpit"), style) };
    reponse == IDYES
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier_de_la_0_30(banc: &str) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join(EXE), "exe").unwrap();
        fs::write(t.path().join(BANC), banc).unwrap();
        fs::write(t.path().join("LICENSE"), "MIT").unwrap();
        t
    }

    #[test]
    fn avec_le_temoin_la_liste_et_la_version_s_ecrivent_et_le_temoin_part() {
        let t = dossier_de_la_0_30(&format!("{TEMOIN}, retiré par la 0.31 à son premier démarrage."));
        fs::write(t.path().join("Aria-Cockpit.exe.ancien"), "0.30").unwrap();
        fs::create_dir_all(t.path().join("versions").join("0.30.1")).unwrap();
        assert!(finir_dans(t.path(), "0.31.0").unwrap());
        assert!(!t.path().join("Aria-Cockpit.exe.ancien").exists());
        assert!(
            t.path().join("versions").join("0.30.1").exists(),
            "la version gardée reste"
        );
        assert!(!t.path().join(BANC).exists());
        let liste = fs::read_to_string(t.path().join("fichiers.txt")).unwrap();
        assert_eq!(liste, "Aria-Cockpit.exe\nBUILDINFO.txt\nLICENSE\n");
        let infos = fs::read_to_string(t.path().join("BUILDINFO.txt")).unwrap();
        assert_eq!(infos.lines().next(), Some("Aria-Cockpit 0.31.0"));
        // La deuxième fois, il n'y a plus rien à faire.
        assert!(!finir_dans(t.path(), "0.31.0").unwrap());
    }

    #[test]
    fn le_refus_de_desactiver_la_limite_se_retient() {
        let t = tempfile::tempdir().unwrap();
        assert!(!limite_gardee(t.path()));
        garder_la_limite(t.path());
        assert!(limite_gardee(t.path()));
    }

    #[test]
    fn le_dossier_porte_le_nom_de_l_exe() {
        assert_eq!(format!("{DOSSIER}.exe"), EXE);
    }

    #[test]
    fn le_texte_du_script_est_celui_qu_on_reconnait() {
        let script = include_str!("../../tools/transition-030.ps1");
        assert!(
            script.contains(TEMOIN),
            "tools\\transition-030.ps1 et transition.rs doivent porter le même texte"
        );
    }

    #[test]
    fn un_vrai_banc_ou_un_dossier_sans_temoin_ne_sont_pas_touches() {
        let vrai = dossier_de_la_0_30(&"MZ".repeat(2000));
        assert!(!finir_dans(vrai.path(), "0.31.0").unwrap());
        assert!(vrai.path().join(BANC).exists());
        assert!(!vrai.path().join("fichiers.txt").exists());
        let petit = dossier_de_la_0_30("autre chose");
        assert!(!finir_dans(petit.path(), "0.31.0").unwrap());
        assert!(petit.path().join(BANC).exists());
        let vide = tempfile::tempdir().unwrap();
        assert!(!finir_dans(vide.path(), "0.31.0").unwrap());
        assert_eq!(fs::read_dir(vide.path()).unwrap().count(), 0);
    }

    #[test]
    fn une_liste_deja_presente_est_gardee() {
        let t = dossier_de_la_0_30(TEMOIN);
        fs::write(t.path().join("fichiers.txt"), "Aria-Cockpit.exe\n").unwrap();
        assert!(finir_dans(t.path(), "0.31.0").unwrap());
        assert_eq!(
            fs::read_to_string(t.path().join("fichiers.txt")).unwrap(),
            "Aria-Cockpit.exe\n"
        );
        assert!(!t.path().join("BUILDINFO.txt").exists());
    }
}
