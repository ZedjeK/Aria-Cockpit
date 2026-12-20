//! La lecture des plages et de l'état réglé de la carte NVIDIA par NVML (API documentée par NVIDIA). L'écriture est
//! dans la crate `reglages`. Les fonctions absentes d'un pilote ancien désactivent leur réglage.

// Tout ce module appelle NVML : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};

use crate::nvml::Nvml;
use crate::reglage_gpu::{Identite, Limites};
use crate::telemetrie::Releve;

pub type Appareil = *mut c_void;
pub const HORLOGE_COEUR: u32 = 0;
pub const HORLOGE_MEMOIRE: u32 = 2;
/// `NVML_STRUCT_VERSION(ClockOffset, 1)` : 24 octets, version 1.
const VERSION_DU_DECALAGE: u32 = 0x0100_0018;
const ARCHITECTURE_TURING: u32 = 6;
const ETATS_MAX: usize = 16;
const ETAT_INCONNU: i32 = 32;
/// La fréquence de repos des cartes récentes, si le pilote ne la donne pas.
const REPOS_PAR_DEFAUT: u32 = 210;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Decalage {
    pub version: u32,
    pub sorte: u32,
    pub etat: u32,
    pub valeur: i32,
    pub min: i32,
    pub max: i32,
}

impl Decalage {
    /// Une demande pour l'horloge `sorte`, à l'état de performance maximale.
    #[must_use]
    pub fn demande(sorte: u32, valeur: i32) -> Self {
        Self {
            version: VERSION_DU_DECALAGE,
            sorte,
            valeur,
            ..Self::default()
        }
    }
}

/// La première carte NVIDIA, ouverte par NVML.
pub struct Carte {
    pub nvml: Nvml,
    pub appareil: Appareil,
}

impl Carte {
    #[must_use]
    pub fn ouvrir() -> Option<Self> {
        let nvml = Nvml::ouvrir()?;
        // SAFETY : signature de `nvml.h`.
        let par_rang: unsafe extern "C" fn(u32, *mut Appareil) -> i32 =
            unsafe { nvml.fonction(c"nvmlDeviceGetHandleByIndex_v2") }?;
        let mut appareil = std::ptr::null_mut();
        // SAFETY : pointeur vers une poignée locale.
        (unsafe { par_rang(0, &raw mut appareil) } == 0).then_some(Self { nvml, appareil })
    }

    /// Une valeur entière de la carte.
    #[must_use]
    pub fn entier(&self, nom: &CStr) -> Option<u32> {
        // SAFETY : les fonctions lues ainsi ont la signature (appareil, *mut u32) de `nvml.h`.
        let lire: unsafe extern "C" fn(Appareil, *mut u32) -> i32 = unsafe { self.nvml.fonction(nom) }?;
        let mut valeur = 0;
        // SAFETY : appareil valide, pointeur vers un entier local.
        (unsafe { lire(self.appareil, &raw mut valeur) } == 0).then_some(valeur)
    }

    /// La température du GPU, en °C : le seul relevé que la courbe de ventilation fait chaque seconde.
    #[must_use]
    pub fn temperature(&self) -> Option<u32> {
        // SAFETY : nvmlDeviceGetTemperature(appareil, capteur, *mut unsigned int) ; capteur 0 : le GPU.
        let lire: unsafe extern "C" fn(Appareil, u32, *mut u32) -> i32 =
            unsafe { self.nvml.fonction(c"nvmlDeviceGetTemperature") }?;
        let mut valeur = 0;
        // SAFETY : appareil valide, pointeur vers un entier local.
        (unsafe { lire(self.appareil, 0, &raw mut valeur) } == 0).then_some(valeur)
    }

    /// Deux entiers de la carte, comme `nvmlDeviceGetMinMaxFanSpeed`.
    #[must_use]
    pub fn paire(&self, nom: &CStr) -> Option<(u32, u32)> {
        // SAFETY : signature (appareil, *mut u32, *mut u32).
        let lire: unsafe extern "C" fn(Appareil, *mut u32, *mut u32) -> i32 =
            unsafe { self.nvml.fonction(nom) }?;
        let (mut a, mut b) = (0, 0);
        // SAFETY : deux entiers locaux.
        (unsafe { lire(self.appareil, &raw mut a, &raw mut b) } == 0).then_some((a, b))
    }

    fn texte(&self, nom: &CStr) -> String {
        // SAFETY : signature (appareil, tampon, longueur).
        let lire: Option<unsafe extern "C" fn(Appareil, *mut u8, u32) -> i32> =
            unsafe { self.nvml.fonction(nom) };
        let mut tampon = [0_u8; 96];
        // SAFETY : la longueur passée est celle du tampon.
        match lire.map(|f| unsafe { f(self.appareil, tampon.as_mut_ptr(), 96) }) {
            Some(0) => CStr::from_bytes_until_nul(&tampon)
                .map(|t| t.to_string_lossy().trim().to_owned())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    #[must_use]
    pub fn identite(&self) -> Identite {
        // SAFETY : nvmlSystemGetDriverVersion(tampon, longueur).
        let version: Option<unsafe extern "C" fn(*mut u8, u32) -> i32> =
            unsafe { self.nvml.fonction(c"nvmlSystemGetDriverVersion") };
        let mut tampon = [0_u8; 96];
        // SAFETY : la longueur passée est celle du tampon.
        let pilote = match version.map(|f| unsafe { f(tampon.as_mut_ptr(), 96) }) {
            Some(0) => CStr::from_bytes_until_nul(&tampon)
                .map(|t| t.to_string_lossy().trim().to_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        Identite {
            nom: self.texte(c"nvmlDeviceGetName"),
            uuid: self.texte(c"nvmlDeviceGetUUID"),
            pilote,
        }
    }

    /// Un relevé de la carte et les raisons qui brident ses horloges (`nvmlClocksEventReasons`).
    #[must_use]
    pub fn relever(&self) -> (Releve, Option<u64>) {
        let releve = self
            .nvml
            .carte(0)
            .map(|c| self.nvml.relever(c))
            .unwrap_or_default();
        // SAFETY : signature (appareil, *mut unsigned long long), sous l'un ou l'autre de ses noms.
        let lire: Option<unsafe extern "C" fn(Appareil, *mut u64) -> i32> = unsafe {
            self.nvml
                .fonction(c"nvmlDeviceGetCurrentClocksEventReasons")
                .or_else(|| self.nvml.fonction(c"nvmlDeviceGetCurrentClocksThrottleReasons"))
        };
        let mut raisons = 0_u64;
        // SAFETY : appareil valide, entier local.
        let lu = lire.is_some_and(|f| unsafe { f(self.appareil, &raw mut raisons) } == 0);
        (releve, lu.then_some(raisons))
    }

    /// La limite de puissance posée, ou à défaut celle appliquée.
    #[must_use]
    pub fn puissance(&self) -> Option<u32> {
        self.entier(c"nvmlDeviceGetPowerManagementLimit")
            .or_else(|| self.entier(c"nvmlDeviceGetEnforcedPowerLimit"))
    }

    /// Le décalage d'une horloge : (valeur, minimum, maximum).
    #[must_use]
    pub fn decalage(&self, sorte: u32) -> Option<(i32, i32, i32)> {
        // SAFETY : nvmlDeviceGetClockOffsets(appareil, *mut nvmlClockOffset_t).
        let lire: Option<unsafe extern "C" fn(Appareil, *mut Decalage) -> i32> =
            unsafe { self.nvml.fonction(c"nvmlDeviceGetClockOffsets") };
        if let Some(lire) = lire {
            let mut demande = Decalage::demande(sorte, 0);
            // SAFETY : structure versionnée de 24 octets.
            if unsafe { lire(self.appareil, &raw mut demande) } == 0 {
                return Some((demande.valeur, demande.min, demande.max));
            }
        }
        let (valeur, bornes) = if sorte == HORLOGE_COEUR {
            (
                c"nvmlDeviceGetGpcClkVfOffset",
                c"nvmlDeviceGetGpcClkMinMaxVfOffset",
            )
        } else {
            (
                c"nvmlDeviceGetMemClkVfOffset",
                c"nvmlDeviceGetMemClkMinMaxVfOffset",
            )
        };
        // SAFETY : signature (appareil, *mut i32).
        let lire: unsafe extern "C" fn(Appareil, *mut i32) -> i32 = unsafe { self.nvml.fonction(valeur) }?;
        // SAFETY : signature (appareil, *mut i32, *mut i32).
        let plage: unsafe extern "C" fn(Appareil, *mut i32, *mut i32) -> i32 =
            unsafe { self.nvml.fonction(bornes) }?;
        let (mut v, mut min, mut max) = (0, 0, 0);
        // SAFETY : entiers locaux.
        if unsafe { lire(self.appareil, &raw mut v) } != 0 {
            return None;
        }
        // SAFETY : idem.
        (unsafe { plage(self.appareil, &raw mut min, &raw mut max) } == 0).then_some((v, min, max))
    }

    /// La fréquence de l'état de performance le plus économe.
    fn frequence_de_repos(&self) -> Option<u32> {
        // SAFETY : nvmlDeviceGetSupportedPerformanceStates(appareil, tableau, taille en octets).
        let etats: unsafe extern "C" fn(Appareil, *mut i32, u32) -> i32 =
            unsafe { self.nvml.fonction(c"nvmlDeviceGetSupportedPerformanceStates") }?;
        // SAFETY : nvmlDeviceGetMinMaxClockOfPState(appareil, horloge, état, *min, *max).
        let bornes: unsafe extern "C" fn(Appareil, u32, i32, *mut u32, *mut u32) -> i32 =
            unsafe { self.nvml.fonction(c"nvmlDeviceGetMinMaxClockOfPState") }?;
        let mut tableau = [ETAT_INCONNU; ETATS_MAX];
        let octets = u32::try_from(size_of_val(&tableau)).ok()?;
        // SAFETY : la taille passée est celle du tableau.
        if unsafe { etats(self.appareil, tableau.as_mut_ptr(), octets) } != 0 {
            return None;
        }
        let plus_econome = tableau
            .iter()
            .copied()
            .filter(|e| (0..ETAT_INCONNU).contains(e))
            .max()?;
        let (mut min, mut max) = (0, 0);
        // SAFETY : entiers locaux.
        let statut = unsafe {
            bornes(
                self.appareil,
                HORLOGE_COEUR,
                plus_econome,
                &raw mut min,
                &raw mut max,
            )
        };
        (statut == 0 && min > 0).then_some(min)
    }

    /// Les plages de la carte ; `None` si la puissance ou la fréquence maximale ne se lisent pas.
    #[must_use]
    pub fn limites(&self) -> Option<Limites> {
        let actuelle = self.puissance()?;
        let plage = plage_reglable(
            self.entier(c"nvmlDeviceGetPowerManagementLimit"),
            self.paire(c"nvmlDeviceGetPowerManagementLimitConstraints"),
        );
        let (min, max) = plage.unwrap_or((actuelle, actuelle));
        let usine = plage
            .and_then(|_| self.entier(c"nvmlDeviceGetPowerManagementDefaultLimit"))
            .unwrap_or(actuelle);
        // SAFETY : nvmlDeviceGetMaxClockInfo(appareil, horloge, *mut u32).
        let maximum: unsafe extern "C" fn(Appareil, u32, *mut u32) -> i32 =
            unsafe { self.nvml.fonction(c"nvmlDeviceGetMaxClockInfo") }?;
        let mut frequence_max = 0;
        // SAFETY : entier local.
        if unsafe { maximum(self.appareil, HORLOGE_COEUR, &raw mut frequence_max) } != 0 {
            return None;
        }
        let (_, coeur_min, coeur_max) = self.decalage(HORLOGE_COEUR).unwrap_or_default();
        let (_, memoire_min, memoire_max) = self.decalage(HORLOGE_MEMOIRE).unwrap_or_default();
        Some(Limites {
            puissance_min_mw: min,
            puissance_max_mw: max,
            puissance_usine_mw: usine,
            frequence_min: self.frequence_de_repos().unwrap_or(REPOS_PAR_DEFAUT),
            frequence_max,
            coeur_min,
            coeur_max,
            memoire_min,
            memoire_max,
            plafond_possible: self
                .entier(c"nvmlDeviceGetArchitecture")
                .is_some_and(|a| (ARCHITECTURE_TURING..u32::MAX).contains(&a)),
            puissance_reglable: plage.is_some(),
        })
    }
}

/// La plage de la limite de puissance, si elle se règle. Sur un portable, le pilote donne des bornes mais aucune
/// limite logicielle (`nvmlDeviceGetPowerManagementLimit` refuse) : la limite en vigueur vient de la machine (mode du
/// fabricant, Dynamic Boost), et le pilote refuse qu'on en pose une.
fn plage_reglable(logicielle: Option<u32>, bornes: Option<(u32, u32)>) -> Option<(u32, u32)> {
    logicielle?;
    bornes.filter(|(min, max)| max > min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_puissance_ne_se_regle_qu_avec_une_limite_logicielle_et_des_bornes() {
        // Bureau : limite logicielle et bornes.
        assert_eq!(
            plage_reglable(Some(320_000), Some((150_000, 400_000))),
            Some((150_000, 400_000))
        );
        // Portable (RTX 3060 Laptop relevée le 20/12/2026) : bornes de 1 à 130 W, mais pas de limite logicielle.
        assert_eq!(plage_reglable(None, Some((1_000, 130_000))), None);
        assert_eq!(plage_reglable(Some(80_000), Some((80_000, 80_000))), None);
        assert_eq!(plage_reglable(Some(80_000), None), None);
    }

    #[test]
    fn la_structure_du_decalage_a_la_taille_annoncee() {
        assert_eq!(size_of::<Decalage>(), 24);
        assert_eq!(VERSION_DU_DECALAGE & 0xFF_FFFF, 24);
    }

    /// Sur la vraie machine, en lecture seule : `cargo test -p aria-pc -- --ignored --nocapture`.
    #[test]
    #[ignore = "lit la carte de ce PC"]
    fn les_plages_de_cette_carte() {
        let carte = Carte::ouvrir().unwrap();
        println!("{:?}", carte.identite());
        println!("{:?}", carte.limites());
        println!(
            "puissance {:?}, cœur {:?}, mémoire {:?}",
            carte.puissance(),
            carte.decalage(HORLOGE_COEUR),
            carte.decalage(HORLOGE_MEMOIRE)
        );
    }
}
