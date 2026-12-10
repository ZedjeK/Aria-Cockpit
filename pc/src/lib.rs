//! Ce qu'Aria Cockpit sait du PC. Tout est lu, rien n'est modifié. La logique (modèle, lecture des textes, résumé) se
//! teste sans Windows ; seul `inventaire` interroge la machine.

pub mod catalogue;
pub mod diagnostic;
#[cfg(windows)]
pub mod inventaire;
pub mod lecture;
pub mod profil;
pub mod resume;
