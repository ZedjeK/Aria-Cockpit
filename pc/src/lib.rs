//! Ce qu'Aria Cockpit sait du PC. Tout est lu, rien n'est modifié. La logique (modèle, lecture des textes, résumé) se
//! teste sans Windows ; seul `inventaire` interroge la machine.

pub mod catalogue;
pub mod charge;
pub mod demarrage;
pub mod diagnostic;
pub mod fiche;
#[cfg(windows)]
pub mod inventaire;
pub mod lecture;
#[cfg(windows)]
pub mod nvapi;
#[cfg(windows)]
pub mod nvml;
pub mod pilote;
pub mod profil;
pub mod resume;
pub mod telemetrie;
