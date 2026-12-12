//! Le banc qui reste ouvert pour toutes les passes de l'assistant : une fenêtre plein écran, montrée pour le rendu et
//! retirée le reste du temps, pour que l'appli présente les résultats. Il lit ses commandes
//! sur son entrée, une par ligne en JSON, et écrit un rapport par passe sur sa sortie. Il s'arrête quand l'entrée se
//! ferme : si l'appli disparaît, il ne reste pas à l'écran.

use std::io::{BufRead, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde::Deserialize;
use windows::core::w;

use crate::appareil::Resultat;
use crate::fenetre::{self, Fenetre};
use crate::passe::{self, Hote};

/// Entre deux messages de la fenêtre quand rien n'est demandé.
const ATTENTE: Duration = Duration::from_millis(50);
/// Une commande tient en quelques dizaines d'octets.
const COMMANDE_MAX: usize = 4096;

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Commande {
    /// Les options d'une passe, comme après `--banc`.
    Passe(Vec<String>),
    /// Retirer la fenêtre et laisser ce processus passer devant.
    Cacher(u32),
    Montrer(bool),
}

fn lire(ligne: &str) -> Option<Commande> {
    (ligne.len() <= COMMANDE_MAX)
        .then(|| serde_json::from_str(ligne).ok())
        .flatten()
}

/// Sert les passes jusqu'à la fermeture de l'entrée.
///
/// # Errors
/// La fenêtre ne s'ouvre pas.
pub fn servir() -> Resultat<()> {
    fenetre::rester_eveille();
    // Cachée jusqu'à la première demande de la montrer.
    let ecran = Fenetre::ouvrir(w!("Aria Bench"), true, false)?;
    let mut hote = Hote::nouveau(&ecran);
    let (envoyer, commandes) = mpsc::channel();
    std::thread::spawn(move || {
        for ligne in std::io::stdin().lock().lines() {
            let Ok(ligne) = ligne else { break };
            if envoyer.send(ligne).is_err() {
                break;
            }
        }
    });
    loop {
        match commandes.recv_timeout(ATTENTE) {
            Ok(ligne) => match lire(&ligne) {
                Some(Commande::Passe(options)) => {
                    let rapport = passe::executer_dans(&options, &mut hote);
                    let ecrit = serde_json::to_string(&rapport).ok().is_some_and(|texte| {
                        let mut sortie = std::io::stdout().lock();
                        writeln!(sortie, "{texte}").and_then(|()| sortie.flush()).is_ok()
                    });
                    // Plus personne ne lit : l'appli est partie.
                    if !ecrit {
                        break;
                    }
                }
                Some(Commande::Cacher(devant)) => ecran.cacher(devant),
                Some(Commande::Montrer(true)) => ecran.montrer(),
                Some(Commande::Montrer(false)) | None => {}
            },
            // Rien à faire : la fenêtre répond à Windows, Échap n'a rien à arrêter.
            Err(RecvTimeoutError::Timeout) => {
                let _ = ecran.traiter_les_messages();
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_commandes_se_lisent_et_le_reste_est_ignore() {
        assert_eq!(
            lire(r#"{"passe":["--calcul","--duree","60"]}"#),
            Some(Commande::Passe(vec![
                "--calcul".to_owned(),
                "--duree".to_owned(),
                "60".to_owned()
            ]))
        );
        assert_eq!(lire(r#"{"cacher":1234}"#), Some(Commande::Cacher(1234)));
        assert_eq!(lire(r#"{"montrer":true}"#), Some(Commande::Montrer(true)));
        assert_eq!(lire(r#"{"effacer":"C:\\"}"#), None);
        assert_eq!(lire(&"x".repeat(COMMANDE_MAX + 1)), None);
    }
}
