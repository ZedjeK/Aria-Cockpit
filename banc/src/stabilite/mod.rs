//! Les contrôles de stabilité : la carte calcule des choses dont le résultat est connu, et tout écart la condamne.
//! Le rendu 3D ne sollicite ni le cœur ni la mémoire comme une IA locale : un réglage qui tient au rendu peut faire
//! fauter la carte au calcul. Aucun réglage n'est modifié.

#[cfg(windows)]
mod calcul;
#[cfg(windows)]
mod controle;
#[cfg(windows)]
mod materiel;
#[cfg(windows)]
mod memoire;
#[cfg(windows)]
mod occupation;
#[cfg(windows)]
mod releve;
pub mod trace;
#[cfg(windows)]
mod transitions;
pub mod verdict;

#[cfg(windows)]
pub(crate) use controle::controler;
