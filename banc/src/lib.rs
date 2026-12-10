//! Le banc d'essai d'Aria Cockpit : ce qui fait travailler la carte graphique et vérifie ses résultats.
//!
//! Il tourne dans un processus à part (le même exe), pour qu'une carte qui décroche n'emporte pas l'appli. Il ne
//! modifie aucun réglage de la carte.

#[cfg(windows)]
pub mod cuda;
pub mod tensor;
