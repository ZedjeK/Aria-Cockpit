//! Les tâches de la 0.30 (C#) qui lancent une copie de l'ancien exe rangée dans `Program Files\Aria Cockpit`, que la
//! mise à jour ne remplace pas : « Démarrer avec Windows », par laquelle l'ancienne version reviendrait à chaque
//! ouverture de session, et la limite de charge de la batterie, reposée avec les droits. Y toucher demande l'accord de
//! l'utilisateur (appli\src\transition.rs).

use std::path::Path;

use crate::systeme::Issue;
use crate::windows_reel::{executer, sortie_de};

const TACHE: &str = r"Aria Cockpit\Zone de notification";
const LIMITE: &str = r"Aria Cockpit\Limite de charge";

/// La commande qu'une tâche lance, d'après sa définition XML.
fn commande_de(xml: &str) -> Option<String> {
    let (_, reste) = xml.split_once("<Command>")?;
    let (commande, _) = reste.split_once("</Command>")?;
    Some(commande.trim().trim_matches('"').replace("&quot;", ""))
}

/// La commande lance-t-elle un fichier de la copie que la 0.30 range dans `Program Files\Aria Cockpit` ? Une tâche du
/// même nom qui lancerait autre chose n'est pas celle de la 0.30 : l'appli n'y touche pas.
fn est_la_copie_de_la_0_30(commande: &str, programmes: &Path) -> bool {
    let normal = |texte: &str| texte.trim().trim_matches('"').replace('/', "\\").to_lowercase();
    let dossier = normal(&programmes.join("Aria Cockpit").to_string_lossy());
    let commande = normal(commande);
    commande
        .strip_prefix(&dossier)
        .and_then(|reste| reste.strip_prefix('\\'))
        .is_some_and(|fichier| {
            fichier
                .split('\\')
                .all(|partie| !matches!(partie, "" | "." | ".."))
        })
}

/// La tâche lance-t-elle la copie de la 0.30 ? Lue par le processus élevé : sans les droits, sa définition peut être
/// illisible, et une tâche qu'on ne sait pas lire reste telle quelle.
fn lance_la_0_30(tache: &str) -> bool {
    let Some(programmes) = aria_pc::inventaire::programmes() else {
        return false;
    };
    sortie_de("schtasks.exe", &["/Query", "/TN", tache, "/XML"])
        .ok()
        .and_then(|xml| commande_de(&xml))
        .is_some_and(|commande| est_la_copie_de_la_0_30(&commande, &programmes))
}

/// Refuse de toucher à une tâche qui ne lance pas la copie de la 0.30.
fn controler_la_tache(tache: &str) -> Issue {
    if lance_la_0_30(tache) {
        Ok(())
    } else {
        Err(format!(
            "La tâche « {tache} » ne lance pas la copie de la 0.30 : elle est laissée telle quelle."
        ))
    }
}

/// La tâche de la 0.30 est-elle encore là ?
#[must_use]
pub fn existe() -> bool {
    executer("schtasks.exe", &["/Query", "/TN", TACHE]).is_ok()
}

/// La tâche « Zone de notification » lance-t-elle bien la copie de la 0.30 ? À demander avant de la remplacer.
///
/// # Errors
/// Elle lance autre chose, ou sa définition est illisible.
pub fn controler() -> Issue {
    controler_la_tache(TACHE)
}

/// Une tâche du dossier « Aria Cockpit » de la 0.30 lance-t-elle bien sa copie ? Faux si elle est absente, ou si sa
/// définition est illisible.
#[must_use]
pub fn est_de_la_0_30(tache: &str) -> bool {
    lance_la_0_30(tache)
}

/// Retire la tâche de la 0.30.
///
/// # Errors
/// Elle lance autre chose que la copie de la 0.30, ou le planificateur refuse.
pub fn retirer() -> Issue {
    controler_la_tache(TACHE)?;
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
/// Elle lance autre chose que la copie de la 0.30, ou le planificateur refuse.
pub fn desactiver_la_limite() -> Issue {
    controler_la_tache(LIMITE)?;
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
    const PROGRAMMES: &str = r"C:\Program Files";

    fn de_la_0_30(commande: &str) -> bool {
        est_la_copie_de_la_0_30(commande, Path::new(PROGRAMMES))
    }

    #[test]
    fn la_copie_de_la_0_30_est_reconnue() {
        assert!(de_la_0_30(r"C:\Program Files\Aria Cockpit\Aria-Cockpit.exe"));
        assert!(de_la_0_30(r#""C:\Program Files\Aria Cockpit\Aria Cockpit.exe""#));
        // Windows ne distingue pas les majuscules, ni les deux barres.
        assert!(de_la_0_30(r"c:/program files/ARIA COCKPIT/aria-cockpit.exe"));
    }

    #[test]
    fn une_tache_qui_lance_autre_chose_n_est_pas_celle_de_la_0_30() {
        // La 0.31 elle-même, dans son dossier à trait d'union.
        assert!(!de_la_0_30(r"C:\Program Files\Aria-Cockpit\Aria-Cockpit.exe"));
        assert!(!de_la_0_30(r"C:\Users\Moi\Aria Cockpit\Aria-Cockpit.exe"));
        assert!(!de_la_0_30(r"C:\Windows\System32\cmd.exe"));
        // Un dossier voisin qui commence pareil.
        assert!(!de_la_0_30(r"C:\Program Files\Aria Cockpit Autre\x.exe"));
        assert!(!de_la_0_30(r"C:\Program Files\Aria Cockpit"));
        assert!(!de_la_0_30(r"C:\Program Files\Aria Cockpit\"));
        assert!(!de_la_0_30(""));
    }

    #[test]
    fn un_chemin_qui_remonte_ne_passe_pas() {
        assert!(!de_la_0_30(r"C:\Program Files\Aria Cockpit\..\Autre\x.exe"));
        assert!(!de_la_0_30(r"C:\Program Files\Aria Cockpit\.\x.exe"));
    }

    #[test]
    fn la_commande_se_lit_dans_la_definition_de_la_tache() {
        let xml = r#"<Task><Actions Context="Author"><Exec><Command>"C:\Program Files\Aria Cockpit\Aria-Cockpit.exe"</Command><Arguments>--tray</Arguments></Exec></Actions></Task>"#;
        assert_eq!(
            commande_de(xml).as_deref(),
            Some(r"C:\Program Files\Aria Cockpit\Aria-Cockpit.exe")
        );
        let echappee = "<Exec><Command>&quot;C:\\Program Files\\Aria Cockpit\\a.exe&quot;</Command></Exec>";
        assert_eq!(
            commande_de(echappee).as_deref(),
            Some(r"C:\Program Files\Aria Cockpit\a.exe")
        );
        assert_eq!(commande_de("<Task></Task>"), None);
    }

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
