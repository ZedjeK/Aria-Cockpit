//! L'état de la carte lu par NVML (`nvml.dll`, installée avec le pilote NVIDIA) : état de performance et fréquences,
//! toutes les 100 ms. Lecture seule. La bibliothèque est chargée depuis `System32` seulement : le banc peut tourner en
//! administrateur.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

use crate::stabilite::trace::Trace;

const HORLOGE_COEUR: u32 = 0;
const HORLOGE_MEMOIRE: u32 = 2;
const PERIODE: Duration = Duration::from_millis(100);

type Carte = *mut c_void;

struct Nvml {
    fermer: unsafe extern "system" fn() -> i32,
    nombre: unsafe extern "system" fn(*mut u32) -> i32,
    carte: unsafe extern "system" fn(u32, *mut Carte) -> i32,
    nom: unsafe extern "system" fn(Carte, *mut u8, u32) -> i32,
    etat: unsafe extern "system" fn(Carte, *mut u32) -> i32,
    horloge: unsafe extern "system" fn(Carte, u32, *mut u32) -> i32,
}

impl Nvml {
    /// Charge et initialise la bibliothèque ; `None` si elle manque ou refuse.
    #[allow(unsafe_code)]
    fn ouvrir() -> Option<Self> {
        // SAFETY : nom constant, recherche limitée à System32 ; la bibliothèque reste chargée jusqu'à la fin du
        // processus, donc les pointeurs de fonction restent valides.
        let module = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        macro_rules! fonction {
            ($nom:literal, $($type:ty),*) => {{
                // SAFETY : nom terminé par un zéro, module chargé ci-dessus.
                let adresse = unsafe { GetProcAddress(module, PCSTR(concat!($nom, "\0").as_ptr())) }?;
                // SAFETY : la signature est celle que l'API NVML documente pour ce nom.
                unsafe {
                    std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn($($type),*) -> i32,
                    >(adresse)
                }
            }};
        }
        let ouvrir = fonction!("nvmlInit_v2",);
        let nvml = Self {
            fermer: fonction!("nvmlShutdown",),
            nombre: fonction!("nvmlDeviceGetCount_v2", *mut u32),
            carte: fonction!("nvmlDeviceGetHandleByIndex_v2", u32, *mut Carte),
            nom: fonction!("nvmlDeviceGetName", Carte, *mut u8, u32),
            etat: fonction!("nvmlDeviceGetPerformanceState", Carte, *mut u32),
            horloge: fonction!("nvmlDeviceGetClockInfo", Carte, u32, *mut u32),
        };
        // SAFETY : appel sans pointeur.
        (unsafe { ouvrir() } == 0).then_some(nvml)
    }

    /// La carte du banc, reconnue par son nom, ou la seule carte NVIDIA.
    #[allow(unsafe_code)]
    fn trouver(&self, nom_voulu: &str) -> Option<Carte> {
        let mut total = 0_u32;
        // SAFETY : pointeur vers un entier local.
        if unsafe { (self.nombre)(&raw mut total) } != 0 {
            return None;
        }
        let carte = |rang: u32| {
            let mut carte: Carte = std::ptr::null_mut();
            // SAFETY : pointeur vers une poignée locale.
            (unsafe { (self.carte)(rang, &raw mut carte) } == 0).then_some(carte)
        };
        let nommee = (0..total).filter_map(carte).find(|c| {
            let mut nom = [0_u8; 96];
            // SAFETY : la taille passée est celle du tampon.
            if unsafe { (self.nom)(*c, nom.as_mut_ptr(), 96) } != 0 {
                return false;
            }
            std::ffi::CStr::from_bytes_until_nul(&nom)
                .is_ok_and(|n| n.to_string_lossy().trim().eq_ignore_ascii_case(nom_voulu.trim()))
        });
        nommee.or_else(|| (total == 1).then(|| carte(0)).flatten())
    }

    #[allow(unsafe_code)]
    fn relever(&self, carte: Carte, trace: &mut Trace) {
        let (mut etat, mut coeur, mut memoire) = (0_u32, 0_u32, 0_u32);
        // SAFETY : carte rendue par NVML, pointeurs vers des entiers locaux.
        let lu = unsafe {
            (self.etat)(carte, &raw mut etat) == 0
                && (self.horloge)(carte, HORLOGE_COEUR, &raw mut coeur) == 0
                && (self.horloge)(carte, HORLOGE_MEMOIRE, &raw mut memoire) == 0
        };
        if lu {
            trace.ajouter(etat, coeur, memoire);
        }
    }
}

/// Relève la carte nommée tant que `tourner` est vrai ; `None` si son état ne peut pas être lu. À lancer sur un fil
/// à part.
#[allow(unsafe_code)]
pub(crate) fn suivre(nom_de_carte: &str, tourner: &AtomicBool) -> Option<Trace> {
    let nvml = Nvml::ouvrir()?;
    let trace = nvml.trouver(nom_de_carte).map(|carte| {
        let mut trace = Trace::default();
        while tourner.load(Ordering::Relaxed) {
            nvml.relever(carte, &mut trace);
            std::thread::sleep(PERIODE);
        }
        trace
    });
    // SAFETY : referme l'initialisation faite par `ouvrir`.
    unsafe { (nvml.fermer)() };
    trace
}
