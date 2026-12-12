//! Le profil global du pilote NVIDIA : identifiants publiés, état des écrans et règles de décision. Les appels au
//! pilote sont dans `nvapi` (lecture) et dans la crate `reglages` (écriture).

use serde::Serialize;

use crate::profil::{Ecran, Profil};

/// Identifiants et valeurs des réglages, tels que NVIDIA les publie (SDK NVAPI, `NvApiDriverSettings.h`).
pub mod drs {
    /// « Maximum pre-rendered frames ».
    pub const FAIBLE_LATENCE: u32 = 0x007B_A09E;
    pub const VSYNC: u32 = 0x00A8_79CF;
    pub const LIMITE_D_IMAGES: u32 = 0x1083_5002;
    pub const FREQUENCE_PREFEREE: u32 = 0x0064_B541;
    /// Taille du cache des shaders, en Mo.
    pub const CACHE_DES_SHADERS: u32 = 0x00AC_8497;
    pub const ALIMENTATION: u32 = 0x1057_EB71;
    /// « Enable G-SYNC globally ».
    pub const MODE_VRR: u32 = 0x1194_F158;
    pub const OPTIMUS_COMPATIBILITE: u32 = 0x10F9_DC80;
    pub const OPTIMUS_RENDU: u32 = 0x10F9_DC81;

    pub const VRR_COUPE: u32 = 0;
    pub const VRR_PLEIN_ECRAN: u32 = 1;
    pub const VRR_FENETRE_AUSSI: u32 = 2;
    pub const VSYNC_CHOIX_DU_JEU: u32 = 0x6092_5292;
    pub const VSYNC_COUPEE: u32 = 0x0841_6747;
    pub const VSYNC_FORCEE: u32 = 0x4781_4940;
    pub const VSYNC_MOITIE: u32 = 0x3261_0244;
    pub const VSYNC_TIERS: u32 = 0x7127_1021;
    pub const VSYNC_QUART: u32 = 0x1324_5256;
    pub const VSYNC_RAPIDE: u32 = 0x1888_8888;
    pub const FREQUENCE_LA_PLUS_ELEVEE: u32 = 1;
    /// 16 Go, la valeur d'usine.
    pub const CACHE_PAR_DEFAUT: u32 = 0x4000;
    pub const CACHE_ILLIMITE: u32 = 0xFFFF_FFFF;
    pub const ALIMENTATION_MAXIMALE: u32 = 1;
    /// « Normal », la valeur d'usine.
    pub const ALIMENTATION_NORMALE: u32 = 5;
    pub const OPTIMUS_NVIDIA: u32 = 0x01;
    /// La valeur d'usine.
    pub const OPTIMUS_AUTOMATIQUE: u32 = 0x10;
}

/// Marge sous la fréquence maximale avec G-SYNC (au moins 3 images/s).
pub const MARGE_GSYNC: u32 = 3;

/// Un réglage du profil global tel que le pilote le rend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValeurPilote {
    /// `None` : le réglage n'est pas dans le profil, la valeur d'usine s'applique.
    pub valeur: Option<u32>,
    /// Choisie par l'utilisateur, et non prédéfinie par NVIDIA.
    pub choisie: bool,
}

/// L'état G-SYNC d'un écran.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatVrr {
    pub actif: bool,
    /// L'écran et son branchement permettent G-SYNC.
    pub possible: bool,
    pub demande: bool,
    pub en_cours: bool,
}

impl EtatVrr {
    /// G-SYNC activé globalement ne rend pas VRR un écran qui ne l'est pas.
    #[must_use]
    pub fn allume(self) -> bool {
        self.possible && (self.demande || self.actif || self.en_cours)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Plage {
    Complete,
    Limitee,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Politique {
    Pilote,
    Utilisateur,
}

/// Les couleurs envoyées à un écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Couleurs {
    pub politique: Politique,
    pub plage: Plage,
    pub rgb: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EcranNvidia {
    /// Nom de la sortie pour Windows (`\\.\DISPLAY1`).
    pub sortie: String,
    pub vrr: Option<EtatVrr>,
    pub couleurs: Option<Couleurs>,
}

/// Ce que le pilote a répondu pendant l'analyse.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiloteNvidia {
    /// Le pilote ne répond pas.
    pub erreur: Option<String>,
    /// Le pilote répond, mais son profil global est illisible.
    pub erreur_reglages: Option<String>,
    pub ecrans: Vec<EcranNvidia>,
}

impl PiloteNvidia {
    #[must_use]
    pub fn ecran(&self, sortie: &str) -> Option<&EcranNvidia> {
        self.ecrans.iter().find(|e| e.sortie.eq_ignore_ascii_case(sortie))
    }
}

/// L'écran est-il relié à la carte NVIDIA ?
#[must_use]
pub fn relie_a_nvidia(ecran: &Ecran) -> bool {
    ecran.carte.to_ascii_lowercase().contains("nvidia")
}

impl Profil {
    /// L'écran principal, s'il est piloté par la carte NVIDIA.
    #[must_use]
    pub fn ecran_principal_nvidia(&self) -> Option<&Ecran> {
        self.ecrans.iter().find(|e| e.principal && relie_a_nvidia(e))
    }

    /// Portable à deux puces graphiques : celle du processeur et la carte NVIDIA.
    #[must_use]
    pub fn optimus(&self) -> bool {
        self.portable() && self.carte_nvidia().is_some() && self.cartes.iter().any(|c| c.integree())
    }
}

/// La taille du cache des shaders, en clair.
#[must_use]
pub fn taille_du_cache(mo: u32) -> String {
    match mo {
        0 => "Désactivé".to_owned(),
        drs::CACHE_ILLIMITE => "Illimité".to_owned(),
        m if m < 1024 => format!("{m} Mo"),
        m if m % 1024 == 0 => format!("{} Go", m / 1024),
        m => format!("{:.1} Go", f64::from(m) / 1024.0).replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_sync_n_est_allume_que_si_l_ecran_le_permet() {
        let mut etat = EtatVrr {
            demande: true,
            ..EtatVrr::default()
        };
        assert!(!etat.allume());
        etat.possible = true;
        assert!(etat.allume());
        etat.demande = false;
        assert!(!etat.allume());
    }

    #[test]
    fn la_taille_du_cache_se_lit() {
        for (mo, attendu) in [
            (0, "Désactivé"),
            (512, "512 Mo"),
            (drs::CACHE_PAR_DEFAUT, "16 Go"),
            (1536, "1,5 Go"),
            (drs::CACHE_ILLIMITE, "Illimité"),
        ] {
            assert_eq!(taille_du_cache(mo), attendu);
        }
    }
}
