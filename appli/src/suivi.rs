//! Le suivi d'une opération qui ne sait pas dire où elle en est : elle se montre quand même, du début à la fin.
//! Une opération qui connaît sa progression se sert directement de `taches`.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use aria_coeur::fenetre::taches::{self, Tache};
use tauri::AppHandle;

/// L'écart entre deux rappels : une interface qui commence à écouter en cours de route apprend l'opération ainsi.
const RAPPEL: Duration = Duration::from_secs(1);

/// Mène `travail` sur ce fil en rappelant chaque seconde qu'il tourne.
pub fn rappeler<T>(tache: &Tache, detail: &str, travail: impl FnOnce() -> T) -> T {
    tache.avancer(None, detail);
    battre(RAPPEL, || tache.avancer(None, detail), travail)
}

/// Mène `travail` dans une tâche à son nom, sans progression connue.
///
/// # Errors
/// Celle de `travail`, que la tâche montre aussi.
pub fn suivre<T>(
    app: &AppHandle,
    libelle: &str,
    detail: &str,
    travail: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let tache = taches::commencer(app, libelle);
    let issue = rappeler(&tache, detail, travail);
    tache.finir(issue.as_ref().map(|_| String::new()).map_err(Clone::clone));
    issue
}

/// Appelle `battement` à chaque `pause` tant que `travail` tourne. Le travail reste sur le fil de l'appelant.
fn battre<T>(pause: Duration, battement: impl Fn() + Send, travail: impl FnOnce() -> T) -> T {
    // Lâché à la fin du travail, même s'il panique : le fil des battements s'arrête alors aussitôt.
    let (fin, attente) = mpsc::channel::<()>();
    std::thread::scope(|fils| {
        fils.spawn(move || {
            while attente.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
                battement();
            }
        });
        let _fin = fin;
        travail()
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    use super::*;

    #[test]
    fn le_travail_se_rappelle_tant_qu_il_tourne_et_rend_sa_valeur() {
        let battements = AtomicU32::new(0);
        let rendu = battre(
            Duration::from_millis(5),
            || {
                battements.fetch_add(1, Ordering::SeqCst);
            },
            || {
                let debut = Instant::now();
                while battements.load(Ordering::SeqCst) < 3 && debut.elapsed() < Duration::from_secs(10) {
                    std::thread::yield_now();
                }
                42
            },
        );
        assert_eq!(rendu, 42);
        assert!(battements.load(Ordering::SeqCst) >= 3);
    }

    #[test]
    fn un_travail_court_n_attend_pas_le_prochain_rappel() {
        let debut = Instant::now();
        battre(Duration::from_secs(60), || {}, || {});
        assert!(debut.elapsed() < Duration::from_secs(30));
    }
}
