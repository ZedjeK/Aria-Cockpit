//! Les tâches de la 0.30 (C#) qui lancent une copie de l'ancien exe rangée dans `Program Files\Aria Cockpit`, que la
//! mise à jour ne remplace pas : « Démarrer avec Windows », par laquelle l'ancienne version reviendrait à chaque
//! ouverture de session, et la limite de charge de la batterie, reposée avec les droits. Y toucher demande l'accord de
//! l'utilisateur (appli\src\transition.rs).

use crate::systeme::Issue;
use crate::windows_reel::{executer, sortie_de};

const TACHE: &str = r"Aria Cockpit\Zone de notification";
const LIMITE: &str = r"Aria Cockpit\Limite de charge";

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

/// La tâche de la limite de charge de la 0.30 est-elle encore là, et activée ?
#[must_use]
pub fn limite_active() -> bool {
    sortie_de("schtasks.exe", &["/Query", "/TN", LIMITE, "/XML"]).is_ok_and(|xml| activee(&xml))
}

/// Désactive la tâche de la limite de charge, sans la supprimer.
///
/// # Errors
/// Le refus du planificateur.
pub fn desactiver_la_limite() -> Issue {
    executer("schtasks.exe", &["/Change", "/TN", LIMITE, "/DISABLE"])
}

/// D'après sa définition XML, la tâche est-elle activée ? Le planificateur ne l'écrit que dans ses réglages quand elle
/// ne l'est pas ; chaque déclencheur porte le sien, qui ne compte pas.
fn activee(xml: &str) -> bool {
    xml.split_once("<Settings>")
        .and_then(|(_, reste)| reste.split_once("</Settings>"))
        .is_none_or(|(reglages, _)| !reglages.contains("<Enabled>false</Enabled>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECLENCHEUR: &str = "<Triggers><LogonTrigger><Enabled>false</Enabled></LogonTrigger></Triggers>";

    #[test]
    fn une_tache_desactivee_ne_compte_plus() {
        let xml =
            format!("<Task>{DECLENCHEUR}<Settings>\r\n  <Enabled>false</Enabled>\r\n</Settings></Task>");
        assert!(!activee(&xml));
    }

    #[test]
    fn seul_le_reglage_de_la_tache_compte_pas_celui_d_un_declencheur() {
        let xml = format!("<Task>{DECLENCHEUR}<Settings><Hidden>false</Hidden></Settings></Task>");
        assert!(activee(&xml));
    }
}
