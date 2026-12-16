//! Ce que les réglages demandent à Windows. Une seule porte : on voit d'un coup d'œil tout ce que l'appli peut changer,
//! et les tests en donnent une imitation.

use aria_pc::charge::{Fabricant, LimiteDeCharge};
use aria_pc::pilote::{Couleurs, EtatVrr, Plage, Politique, ValeurPilote};
use serde::{Deserialize, Serialize};

use crate::gpu::Gpu;

/// La ruche du registre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ruche {
    Utilisateur,
    Machine,
}

/// Une valeur du registre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Donnee {
    Mot(u32),
    Long(u64),
    Texte(String),
    Octets(Vec<u8>),
}

pub type Issue<T = ()> = Result<T, String>;

/// Ce que le processus élevé a fait des réglages qu'on lui a confiés, dans l'ordre reçu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confie {
    pub point_cree: bool,
    pub point_message: String,
    pub issues: Vec<Issue>,
}

pub trait Systeme: Send + Sync {
    fn lire(&self, ruche: Ruche, cle: &str, nom: &str) -> Option<Donnee>;
    fn cle_existe(&self, ruche: Ruche, cle: &str) -> bool;
    /// Les noms des sous-clés ; vide si la clé manque.
    fn sous_cles(&self, ruche: Ruche, cle: &str) -> Vec<String>;
    fn ecrire(&self, ruche: Ruche, cle: &str, nom: &str, valeur: &Donnee) -> Issue;
    fn effacer(&self, ruche: Ruche, cle: &str, nom: &str) -> Issue;

    /// Le plan d'alimentation actif (identifiant GUID en minuscules).
    fn plan_actif(&self) -> Issue<String>;
    fn activer_plan(&self, plan: &str) -> Issue;
    fn plan_existe(&self, plan: &str) -> bool;
    fn etat_minimal(&self, plan: &str) -> Issue<u32>;
    fn regler_etat_minimal(&self, plan: &str, pourcent: u32) -> Issue;
    /// Le « mode d'alimentation » de Windows 11.
    fn mode_alimentation(&self) -> Issue<String>;
    fn regler_mode_alimentation(&self, mode: &str) -> Issue;
    fn sur_secteur(&self) -> bool;

    fn souris(&self) -> Issue<[i32; 3]>;
    fn regler_souris(&self, valeurs: [i32; 3]) -> Issue;
    fn animations(&self) -> Issue<bool>;
    fn regler_animations(&self, actives: bool) -> Issue;

    fn frequence(&self, sortie: &str) -> Issue<u32>;
    /// Essaie d'abord le mode : refusé par le pilote, rien n'est changé.
    fn regler_frequence(&self, sortie: &str, hertz: u32) -> Issue;

    /// Taille de `hiberfil.sys`, s'il existe.
    fn fichier_hibernation(&self) -> Option<u64>;
    fn regler_hibernation(&self, active: bool) -> Issue;

    /// Configure, arrête ou démarre un service par `sc.exe`.
    fn commande_service(&self, arguments: &[&str]) -> Issue;

    /// Retire un paquet d'application (nom complet) pour le compte courant.
    fn retirer_paquet(&self, nom_complet: &str) -> Issue;
    /// Ouvre le Microsoft Store sur une recherche, sans les droits de l'appli.
    fn ouvrir_le_store(&self, requete: &str) -> Issue;
    /// La fonction Recall est-elle installée (PC Copilot+) ?
    fn recall_present(&self) -> bool;

    /// La limite de charge du BIOS, relue à chaque appel.
    fn limite_de_charge(&self, fabricant: Fabricant) -> Option<LimiteDeCharge>;
    /// Écrit un attribut du BIOS Dell, sans mot de passe.
    fn ecrire_bios_dell(&self, attribut: &str, valeur: &str) -> Issue;
    /// Change le « Battery Health Manager » d'un BIOS HP, parmi les choix qu'il propose.
    fn ecrire_bios_hp(&self, valeur: &str) -> Issue;

    /// Un réglage du profil global du pilote NVIDIA.
    fn pilote_lire(&self, identifiant: u32) -> Issue<ValeurPilote>;
    fn pilote_ecrire(&self, identifiant: u32, valeur: u32) -> Issue;
    /// Remet la valeur d'usine : le réglage quitte le profil.
    fn pilote_retablir(&self, identifiant: u32) -> Issue;
    /// L'état G-SYNC d'un écran, relu à chaque appel.
    fn vrr(&self, sortie: &str) -> Option<EtatVrr>;
    fn couleurs(&self, sortie: &str) -> Issue<Couleurs>;
    fn regler_couleurs(&self, sortie: &str, politique: Politique, plage: Plage) -> Issue;

    /// La carte NVIDIA et sa tâche de démarrage ; `None` si NVML ne répond pas.
    fn gpu(&self) -> Option<Box<dyn Gpu>>;

    /// Crée un point de restauration ; rend ce qui s'est passé, dans les deux cas.
    fn point_de_restauration(&self, description: &str) -> (bool, String);

    /// Confie au processus élevé les réglages qui demandent les droits (identifiant, valeur), avec le point de
    /// restauration. `None` : ce Windows-ci les écrit lui-même (processus élevé, console en administrateur, essais).
    ///
    /// Une erreur (accord de Windows refusé…) veut dire que rien n'a été fait.
    fn confier(&self, _point: &str, _valeurs: &[(String, String)]) -> Option<Issue<Confie>> {
        None
    }
}
