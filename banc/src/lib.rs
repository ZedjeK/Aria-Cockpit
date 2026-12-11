//! Le banc d'essai d'Aria Cockpit : ce qui fait travailler la carte graphique et vérifie ses résultats.
//!
//! Il tourne dans un processus à part (le même exe), pour qu'une carte qui décroche n'emporte pas l'appli. Il ne
//! modifie aucun réglage de la carte.

#[cfg(windows)]
pub mod appareil;
#[cfg(windows)]
pub mod cuda;
#[cfg(windows)]
pub mod fenetre;
pub mod images;
pub mod mesures;
pub mod options;
#[cfg(windows)]
pub mod passe;
pub mod prereglage;
#[cfg(windows)]
pub mod rendu;
pub mod scene;
#[cfg(windows)]
pub mod serveur;
pub mod stabilite;
pub mod tensor;
