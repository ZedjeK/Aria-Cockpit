//! Les réglages qu'Aria Cockpit propose. C'est la seule partie de l'appli qui modifie le PC : elle sauvegarde les
//! valeurs d'origine avant d'agir, relit chaque réglage après, et tout se restaure. Rien n'est appliqué sans qu'on le
//! demande. Tout l'accès à Windows passe par [`systeme::Systeme`] : la logique se teste sur un faux.

pub mod catalogue;
#[cfg(windows)]
pub mod donnees_0_30;
pub mod fichiers;
pub mod incidents_notes;
pub mod moteur;
pub mod nettoyage;
pub mod sauvegarde;
pub mod session;
pub mod systeme;
#[cfg(windows)]
pub mod windows_reel;

mod applis;
pub mod assistant;
mod charge;
mod confidentialite;
mod demarrage;
mod nvidia;
mod registre;
pub mod ventilation;
pub mod windows_gpu;
pub mod windows_nettoyage;
mod windows_pilote;
mod windows_reglages;
#[cfg(windows)]
pub mod windows_tache_0_30;
pub mod windows_update_installation;
pub mod windows_ventilateurs;
pub mod winget;

#[cfg(test)]
mod faux;
pub mod gpu;
