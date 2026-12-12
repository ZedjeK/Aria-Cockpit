//! Ce qu'Aria Cockpit sait du PC. Tout est lu, rien n'est modifié. La logique (modèle, lecture des textes, résumé) se
//! teste sans Windows ; seul `inventaire` interroge la machine.

#[cfg(windows)]
pub mod carte_gpu;
pub mod catalogue;
pub mod charge;
pub mod demarrage;
pub mod diagnostic;
pub mod fiche;
pub mod game_ready;
pub mod incidents;
#[cfg(windows)]
pub mod inventaire;
pub mod lecture;
pub mod memoire_video;
#[cfg(windows)]
pub mod nvapi;
#[cfg(windows)]
pub mod nvidia_app;
#[cfg(windows)]
pub mod nvml;
pub mod pilote;
pub mod profil;
pub mod rapport_incidents;
pub mod reglage_gpu;
pub mod resume;
pub mod telemetrie;
pub mod windows_update;
