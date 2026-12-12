//! La tâche « Démarrer avec Windows » de la 0.30 (C#). Elle lance une copie de l'ancien exe rangée dans
//! `Program Files\Aria Cockpit`, que la mise à jour ne remplace pas : l'ancienne version reviendrait à chaque
//! ouverture de session. La retirer demande l'accord de l'utilisateur (appli\src\transition.rs).

use crate::systeme::Issue;
use crate::windows_reel::executer;

const TACHE: &str = r"Aria Cockpit\Zone de notification";

/// La tâche de la 0.30 est-elle encore là ?
#[must_use]
pub fn existe() -> bool {
    executer("schtasks.exe", &["/Query", "/TN", TACHE]).is_ok()
}

/// Retire la tâche de la 0.30.
///
/// # Errors
/// Le refus du planificateur.
pub fn retirer() -> Issue {
    executer("schtasks.exe", &["/Delete", "/TN", TACHE, "/F"])
}
