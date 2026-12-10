//! NVML (`nvml.dll`, installée avec le pilote NVIDIA) : ce que la carte dit d'elle-même. Lecture seule. La
//! bibliothèque est chargée depuis `System32` seulement : l'appli tourne en administrateur.

// Tout ce module appelle NVML : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

use crate::telemetrie::Releve;

const HORLOGE_COEUR: u32 = 0;
const HORLOGE_MEMOIRE: u32 = 2;

type Poignee = *mut c_void;
type Lire = unsafe extern "system" fn(Poignee, *mut u32) -> i32;
type LireSorte = unsafe extern "system" fn(Poignee, u32, *mut u32) -> i32;

/// La charge de la carte, au format de `nvml.h`.
#[repr(C)]
#[derive(Default)]
struct Charge {
    coeur: u32,
    memoire: u32,
}

/// La mémoire de la carte, au format de `nvml.h`.
#[repr(C)]
#[derive(Default)]
struct Memoire {
    totale: u64,
    libre: u64,
    utilisee: u64,
}

/// La bibliothèque chargée et initialisée ; refermée avec elle.
pub struct Nvml {
    /// La bibliothèque chargée, gardée en nombre : la structure passe ainsi d'un fil à l'autre, comme la
    /// bibliothèque elle-même.
    module: usize,
    fermer: unsafe extern "system" fn() -> i32,
    nombre: unsafe extern "system" fn(*mut u32) -> i32,
    carte: unsafe extern "system" fn(u32, *mut Poignee) -> i32,
    nom: unsafe extern "system" fn(Poignee, *mut u8, u32) -> i32,
    etat: Lire,
    horloge: LireSorte,
    horloge_max: LireSorte,
    temperature: LireSorte,
    charge: unsafe extern "system" fn(Poignee, *mut Charge) -> i32,
    memoire: unsafe extern "system" fn(Poignee, *mut Memoire) -> i32,
    puissance: Lire,
    limite: Lire,
    ventilateur: Lire,
}

/// Une carte connue de NVML.
#[derive(Debug, Clone, Copy)]
pub struct Carte(usize);

impl Carte {
    fn poignee(self) -> Poignee {
        self.0 as Poignee
    }
}

impl Nvml {
    /// Charge et initialise la bibliothèque ; `None` sans pilote NVIDIA.
    #[must_use]
    pub fn ouvrir() -> Option<Self> {
        // SAFETY : nom constant, recherche limitée à System32 ; la bibliothèque reste chargée jusqu'à la fin du
        // processus, donc les pointeurs de fonction restent valides.
        let module = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        macro_rules! fonction {
            ($nom:literal as $type:ty) => {{
                // SAFETY : nom terminé par un zéro, module chargé ci-dessus.
                let adresse = unsafe { GetProcAddress(module, PCSTR(concat!($nom, "\0").as_ptr())) }?;
                // SAFETY : la signature est celle que l'API NVML documente pour ce nom.
                unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $type>(adresse) }
            }};
        }
        let ouvrir = fonction!("nvmlInit_v2" as unsafe extern "system" fn() -> i32);
        let nvml = Self {
            module: module.0 as usize,
            fermer: fonction!("nvmlShutdown" as unsafe extern "system" fn() -> i32),
            nombre: fonction!("nvmlDeviceGetCount_v2" as unsafe extern "system" fn(*mut u32) -> i32),
            carte: fonction!(
                "nvmlDeviceGetHandleByIndex_v2" as unsafe extern "system" fn(u32, *mut Poignee) -> i32
            ),
            nom: fonction!("nvmlDeviceGetName" as unsafe extern "system" fn(Poignee, *mut u8, u32) -> i32),
            etat: fonction!("nvmlDeviceGetPerformanceState" as Lire),
            horloge: fonction!("nvmlDeviceGetClockInfo" as LireSorte),
            horloge_max: fonction!("nvmlDeviceGetMaxClockInfo" as LireSorte),
            temperature: fonction!("nvmlDeviceGetTemperature" as LireSorte),
            charge: fonction!(
                "nvmlDeviceGetUtilizationRates" as unsafe extern "system" fn(Poignee, *mut Charge) -> i32
            ),
            memoire: fonction!(
                "nvmlDeviceGetMemoryInfo" as unsafe extern "system" fn(Poignee, *mut Memoire) -> i32
            ),
            puissance: fonction!("nvmlDeviceGetPowerUsage" as Lire),
            limite: fonction!("nvmlDeviceGetEnforcedPowerLimit" as Lire),
            ventilateur: fonction!("nvmlDeviceGetFanSpeed" as Lire),
        };
        // SAFETY : appel sans pointeur.
        (unsafe { ouvrir() } == 0).then_some(nvml)
    }

    /// La fonction exportée de ce nom ; `None` si ce pilote ne l'a pas.
    ///
    /// # Safety
    /// `F` doit être un pointeur de fonction `extern "C"` de la signature que `nvml.h` donne à ce nom.
    #[must_use]
    pub unsafe fn fonction<F: Copy>(&self, nom: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        // SAFETY : nom terminé par un zéro, module chargé par `ouvrir`.
        let adresse =
            unsafe { GetProcAddress(HMODULE(self.module as *mut c_void), PCSTR(nom.as_ptr().cast())) }?;
        // SAFETY : l'appelant garantit que `F` est la signature de cette fonction.
        Some(unsafe { std::mem::transmute_copy::<unsafe extern "system" fn() -> isize, F>(&adresse) })
    }

    fn nombre_de_cartes(&self) -> u32 {
        let mut total = 0_u32;
        // SAFETY : pointeur vers un entier local.
        if unsafe { (self.nombre)(&raw mut total) } == 0 {
            total
        } else {
            0
        }
    }

    /// La carte de ce rang.
    #[must_use]
    pub fn carte(&self, rang: u32) -> Option<Carte> {
        let mut poignee: Poignee = std::ptr::null_mut();
        // SAFETY : pointeur vers une poignée locale.
        (unsafe { (self.carte)(rang, &raw mut poignee) } == 0).then_some(Carte(poignee as usize))
    }

    /// La carte reconnue à son nom, ou la seule carte NVIDIA.
    #[must_use]
    pub fn carte_nommee(&self, nom_voulu: &str) -> Option<Carte> {
        let total = self.nombre_de_cartes();
        let nommee = (0..total).filter_map(|rang| self.carte(rang)).find(|carte| {
            let mut nom = [0_u8; 96];
            // SAFETY : la taille passée est celle du tampon.
            if unsafe { (self.nom)(carte.poignee(), nom.as_mut_ptr(), 96) } != 0 {
                return false;
            }
            CStr::from_bytes_until_nul(&nom)
                .is_ok_and(|n| n.to_string_lossy().trim().eq_ignore_ascii_case(nom_voulu.trim()))
        });
        nommee.or_else(|| (total == 1).then(|| self.carte(0)).flatten())
    }

    fn lire(&self, fonction: Lire, carte: Carte) -> Option<u32> {
        let mut valeur = 0_u32;
        // SAFETY : carte rendue par NVML, pointeur vers un entier local.
        (unsafe { fonction(carte.poignee(), &raw mut valeur) } == 0).then_some(valeur)
    }

    fn lire_sorte(&self, fonction: LireSorte, carte: Carte, sorte: u32) -> Option<u32> {
        let mut valeur = 0_u32;
        // SAFETY : idem.
        (unsafe { fonction(carte.poignee(), sorte, &raw mut valeur) } == 0).then_some(valeur)
    }

    /// L'état de performance et les fréquences du cœur et de la mémoire, en MHz.
    #[must_use]
    pub fn etat_et_frequences(&self, carte: Carte) -> Option<(u32, u32, u32)> {
        Some((
            self.lire(self.etat, carte)?,
            self.lire_sorte(self.horloge, carte, HORLOGE_COEUR)?,
            self.lire_sorte(self.horloge, carte, HORLOGE_MEMOIRE)?,
        ))
    }

    #[must_use]
    pub fn relever(&self, carte: Carte) -> Releve {
        let mut charge = Charge::default();
        // SAFETY : carte rendue par NVML, structure locale au format documenté.
        let charge_lue = unsafe { (self.charge)(carte.poignee(), &raw mut charge) } == 0;
        let mut memoire = Memoire::default();
        // SAFETY : idem.
        let memoire_lue = unsafe { (self.memoire)(carte.poignee(), &raw mut memoire) } == 0;
        Releve {
            temperature: self.lire_sorte(self.temperature, carte, 0),
            charge: charge_lue.then_some(charge.coeur),
            memoire_utilisee: memoire_lue.then_some(memoire.utilisee),
            memoire_totale: memoire_lue.then_some(memoire.totale),
            frequence: self.lire_sorte(self.horloge, carte, HORLOGE_COEUR),
            frequence_max: self
                .lire_sorte(self.horloge_max, carte, HORLOGE_COEUR)
                .filter(|f| *f > 0),
            puissance_mw: self.lire(self.puissance, carte),
            limite_mw: self.lire(self.limite, carte).filter(|l| *l > 0),
            ventilateur: self.lire(self.ventilateur, carte),
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY : referme l'initialisation faite par `ouvrir`.
        unsafe { (self.fermer)() };
    }
}
