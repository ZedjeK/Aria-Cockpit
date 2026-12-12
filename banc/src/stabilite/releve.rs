//! L'état de la carte pendant les transitions : état de performance et fréquences, toutes les 100 ms.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aria_pc::nvml::Nvml;

use crate::stabilite::trace::Trace;

const PERIODE: Duration = Duration::from_millis(100);

/// Relève la carte nommée tant que `tourner` est vrai ; `None` si son état ne peut pas être lu. À lancer sur un fil
/// à part.
pub(crate) fn suivre(nom_de_carte: &str, tourner: &AtomicBool) -> Option<Trace> {
    let nvml = Nvml::ouvrir()?;
    let carte = nvml.carte_nommee(nom_de_carte)?;
    let mut trace = Trace::default();
    while tourner.load(Ordering::Relaxed) {
        if let Some((etat, coeur, memoire)) = nvml.etat_et_frequences(carte) {
            trace.ajouter(etat, coeur, memoire);
        }
        std::thread::sleep(PERIODE);
    }
    Some(trace)
}
