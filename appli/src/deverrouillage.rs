//! La 0.30 réservait le dossier de données aux administrateurs ; la 0.31, sans droits, ne peut rien y écrire, pas même
//! le cache de sa fenêtre. Avant de l'ouvrir : les droits sont rendus à la personne, une fois, par un processus élevé.
//! Juste après la mise à jour faite par la 0.30, l'exe a déjà les droits ; sinon, Windows demande l'accord.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use aria_reglages::donnees_0_30::{desactiver_les_taches, profil_du_compte, rendre_a, verrouille};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, w};

use crate::console::eleve;
use crate::transition::boite;

/// L'argument par lequel l'exe se relance avec les droits, suivi du SID du compte à qui les rendre.
pub const ARGUMENT: &str = "--reprendre-les-droits";
const DOSSIER: &str = ".Aria-Cockpit";
const ATTENTE: Duration = Duration::from_secs(120);

const QUESTION: &str = "La version 0.30 avait réservé tes données (réglages, sauvegardes, journal) aux administrateurs.\n\n\
La nouvelle version travaille sans ces droits : Windows va te demander ton accord, une fois, pour te les rendre. Les \
tâches de démarrage de la 0.30 seront désactivées.\n\nContinuer ?";

fn mon_compte() -> Result<String, String> {
    aria_coeur::canal::windows::decrire(std::process::id())
        .map(|p| p.sid)
        .map_err(|e| format!("Compte illisible : {e}"))
}

/// Avec les droits : rend le dossier au compte `sid`, puis désactive les tâches de la 0.30.
fn rendre(sid: &str) -> Result<(), String> {
    // Aucune jonction posée sans droits n'est suivie par ce processus.
    let _ = aria_coeur::reserve::windows::refuser_les_redirections();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    rendre_a(&profil_du_compte(sid)?.join(DOSSIER), sid)?;
    desactiver_les_taches(&exe)
}

/// `Aria-Cockpit.exe --reprendre-les-droits <sid>` : sans les droits, ne fait rien.
pub fn processus(arguments: &[String]) -> ExitCode {
    match arguments {
        [sid] if eleve() && rendre(sid).is_ok() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Relance ce même exe avec les droits, et attend que le dossier soit rendu.
fn demander_l_accord(exe: &Path, sid: &str, dossier: &Path) -> Result<(), String> {
    let fichier = HSTRING::from(exe.as_os_str());
    let parametres = HSTRING::from(format!("{ARGUMENT} {sid}"));
    let travail = aria_pc::inventaire::system32().ok_or("Le dossier de Windows est introuvable.")?;
    let travail = HSTRING::from(travail.as_os_str());
    // SAFETY : les chaînes vivent le temps de l'appel.
    #[allow(unsafe_code)]
    let code = unsafe { ShellExecuteW(None, w!("runas"), &fichier, &parametres, &travail, SW_HIDE) };
    if code.0 as isize <= 32 {
        return Err("Sans l'accord de Windows, rien n'est changé.".to_owned());
    }
    let limite = Instant::now() + ATTENTE;
    while Instant::now() < limite {
        if !verrouille(dossier) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("Les droits du dossier de données n'ont pas été rendus.".to_owned())
}

/// Relance l'exe sans les droits : c'est l'Explorateur, déjà ouvert sans eux, qui le lance.
fn relancer_sans_les_droits(exe: &Path) -> bool {
    aria_pc::inventaire::system32()
        .and_then(|d| d.parent().map(|windows| windows.join("explorer.exe")))
        .is_some_and(|explorateur| std::process::Command::new(explorateur).arg(exe).spawn().is_ok())
}

/// Le dossier de données du compte.
pub(crate) fn dossier_de_donnees() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(DOSSIER))
}

/// À jouer avant la fenêtre. `Some` : ce lancement s'arrête là, avec ce code.
pub fn avant_la_fenetre() -> Option<ExitCode> {
    let dossier = dossier_de_donnees()?;
    if !verrouille(&dossier) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let deja_eleve = eleve();
    let issue = mon_compte().and_then(|sid| {
        if deja_eleve {
            rendre(&sid)
        } else if boite(QUESTION, true) {
            demander_l_accord(&exe, &sid, &dossier)
        } else {
            Err("Aria Cockpit ne peut pas s'ouvrir sans pouvoir écrire dans ses données.".to_owned())
        }
    });
    match issue {
        // Lancée par la 0.30, l'appli a les droits : la fenêtre, elle, s'ouvre sans.
        Ok(()) if deja_eleve && relancer_sans_les_droits(&exe) => Some(ExitCode::SUCCESS),
        Ok(()) => None,
        Err(raison) => {
            boite(&raison, false);
            Some(ExitCode::FAILURE)
        }
    }
}
