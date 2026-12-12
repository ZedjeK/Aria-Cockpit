//! NVAPI (`nvapi64.dll`, installée avec le pilote NVIDIA) : le chargement et les lectures. Chaque fonction s'obtient
//! par l'identifiant que NVIDIA publie (`nvapi_interface.h`). La bibliothèque vient de `System32` seulement : l'appli
//! tourne en administrateur. Les écritures sont dans la crate `reglages`.

// Tout ce module appelle NVAPI : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::ffi::{CString, c_void};
use std::sync::OnceLock;

use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{s, w};

use crate::pilote::{
    Couleurs, EcranNvidia, EtatVrr, PiloteNvidia, Plage, Politique, ValeurPilote, drs, relie_a_nvidia,
};
use crate::profil::Ecran;

pub const CREER_SESSION: u32 = 0x0694_D52E;
pub const DETRUIRE_SESSION: u32 = 0xDAD9_CFF8;
pub const CHARGER: u32 = 0x375D_BD6B;
pub const ENREGISTRER: u32 = 0xFCBC_7E14;
pub const PROFIL_GLOBAL: u32 = 0x617B_FF9F;
pub const ECRIRE_REGLAGE: u32 = 0x577D_D202;
pub const LIRE_REGLAGE: u32 = 0x73BF_8338;
pub const RETABLIR_REGLAGE: u32 = 0x53F0_381E;
pub const COULEURS: u32 = 0x92F9_D80D;
const INITIALISER: u32 = 0x0150_E828;
const MESSAGE_D_ERREUR: u32 = 0x6C2D_048C;
const IDENTIFIANT_D_ECRAN: u32 = 0xAE45_7190;
const ETAT_VRR: u32 = 0xDF8F_DA57;

const REGLAGE_INTROUVABLE: i32 = -160;

pub type Poignee = *mut c_void;
type Interroger = unsafe extern "C" fn(u32) -> *const c_void;

/// La bibliothèque chargée et initialisée, une fois pour la vie du processus.
pub struct Nvapi {
    interroger: Interroger,
}

impl Nvapi {
    /// # Errors
    /// Pilote absent, incomplet, ou qui refuse.
    pub fn ouvrir() -> Result<&'static Self, String> {
        static NVAPI: OnceLock<Result<Nvapi, String>> = OnceLock::new();
        NVAPI.get_or_init(Self::charger).as_ref().map_err(Clone::clone)
    }

    fn charger() -> Result<Self, String> {
        // SAFETY : nom constant, recherche limitée à System32 ; la bibliothèque reste chargée jusqu'à la fin du
        // processus, donc les pointeurs de fonction restent valides.
        let module = unsafe { LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|_| "nvapi64.dll introuvable : pilote NVIDIA absent ou incomplet".to_owned())?;
        // SAFETY : nom terminé par un zéro, module chargé ci-dessus.
        let adresse = unsafe { GetProcAddress(module, s!("nvapi_QueryInterface")) }
            .ok_or("nvapi64.dll ne fournit pas nvapi_QueryInterface")?;
        // SAFETY : la signature est celle que le SDK NVAPI donne à ce point d'entrée.
        let interroger =
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Interroger>(adresse) };
        let nvapi = Self { interroger };
        // SAFETY : NvAPI_Initialize ne prend aucun argument.
        let initialiser: unsafe extern "C" fn() -> i32 = unsafe { nvapi.fonction(INITIALISER) }?;
        // SAFETY : appel sans pointeur.
        let statut = unsafe { initialiser() };
        nvapi.controler(statut, "initialisation")?;
        Ok(nvapi)
    }

    /// La fonction du pilote que désigne `identifiant`.
    ///
    /// # Safety
    /// `F` doit être un pointeur de fonction `extern "C"` de la signature que le SDK donne à cet identifiant.
    ///
    /// # Errors
    /// Le pilote est trop ancien pour la fournir.
    pub unsafe fn fonction<F: Copy>(&self, identifiant: u32) -> Result<F, String> {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY : fonction exportée par NVAPI, appelée avec un entier.
        let adresse = unsafe { (self.interroger)(identifiant) };
        if adresse.is_null() {
            return Err("fonction absente de ce pilote (pilote trop ancien ?)".to_owned());
        }
        // SAFETY : adresse non nulle ; l'appelant garantit que `F` est la signature de cette fonction.
        Ok(unsafe { std::mem::transmute_copy::<*const c_void, F>(&adresse) })
    }

    /// # Errors
    /// Le statut n'est pas zéro.
    pub fn controler(&self, statut: i32, quoi: &str) -> Result<(), String> {
        if statut == 0 {
            return Ok(());
        }
        let motif = match statut {
            -1 => "erreur du pilote".to_owned(),
            -3 => "non disponible avec ce pilote".to_owned(),
            -5 => "paramètre refusé par le pilote".to_owned(),
            -6 => "aucune carte NVIDIA ne pilote d'écran".to_owned(),
            -9 => "version de structure non prise en charge par ce pilote".to_owned(),
            -137 => "droits administrateur nécessaires".to_owned(),
            -163 => "profil introuvable".to_owned(),
            autre => self
                .message(autre)
                .unwrap_or_else(|| "erreur inconnue".to_owned()),
        };
        Err(format!("{motif} ({quoi}, code {statut})"))
    }

    fn message(&self, statut: i32) -> Option<String> {
        // SAFETY : NvAPI_GetErrorMessage(statut, NvAPI_ShortString).
        let lire: unsafe extern "C" fn(i32, *mut [u8; 64]) -> i32 =
            unsafe { self.fonction(MESSAGE_D_ERREUR) }.ok()?;
        let mut tampon = [0_u8; 64];
        // SAFETY : tampon de la taille d'une NvAPI_ShortString.
        if unsafe { lire(statut, &raw mut tampon) } != 0 {
            return None;
        }
        let fin = tampon.iter().position(|o| *o == 0).unwrap_or(tampon.len());
        let texte = String::from_utf8_lossy(tampon.get(..fin)?).trim().to_owned();
        (!texte.is_empty()).then_some(texte)
    }

    /// L'identifiant NVIDIA d'une sortie Windows (`\\.\DISPLAY1`).
    ///
    /// # Errors
    /// La sortie n'est pas pilotée par la carte NVIDIA.
    pub fn identifiant_d_ecran(&self, sortie: &str) -> Result<u32, String> {
        let nom = CString::new(sortie).map_err(|_| "nom d'écran refusé".to_owned())?;
        // SAFETY : NvAPI_DISP_GetDisplayIdByDisplayName(nom, identifiant).
        let chercher: unsafe extern "C" fn(*const u8, *mut u32) -> i32 =
            unsafe { self.fonction(IDENTIFIANT_D_ECRAN) }?;
        let mut identifiant = 0_u32;
        // SAFETY : chaîne terminée par un zéro, pointeur vers un entier local.
        let statut = unsafe { chercher(nom.as_ptr().cast(), &raw mut identifiant) };
        self.controler(statut, "recherche de l'écran")?;
        Ok(identifiant)
    }
}

/// `NVDRS_SETTING_V1` : 12 320 octets, alignés sur quatre. Les rangs sont en mots de 32 bits.
const MOTS_DU_REGLAGE: usize = 3080;
const RANG_IDENTIFIANT: usize = 1025;
const RANG_GENRE: usize = 1026;
const RANG_PREDEFINI: usize = 1028;
const RANG_VALEUR: usize = 2055;
/// Taille de la structure, et version 1.
const VERSION_DU_REGLAGE: u32 = 0x0001_3020;
const GENRE_ENTIER: u32 = 0;

/// Un réglage au format du pilote.
#[repr(C)]
pub struct ReglageNatif([u32; MOTS_DU_REGLAGE]);

impl ReglageNatif {
    fn vide() -> Box<Self> {
        let mut natif = Box::new(Self([0; MOTS_DU_REGLAGE]));
        natif.poser(0, VERSION_DU_REGLAGE);
        natif
    }

    /// Un réglage entier à écrire.
    #[must_use]
    pub fn entier(identifiant: u32, valeur: u32) -> Box<Self> {
        let mut natif = Self::vide();
        natif.poser(RANG_IDENTIFIANT, identifiant);
        natif.poser(RANG_GENRE, GENRE_ENTIER);
        natif.poser(RANG_VALEUR, valeur);
        natif
    }

    fn poser(&mut self, rang: usize, valeur: u32) {
        if let Some(mot) = self.0.get_mut(rang) {
            *mot = valeur;
        }
    }

    fn mot(&self, rang: usize) -> u32 {
        self.0.get(rang).copied().unwrap_or_default()
    }
}

/// `NV_COLOR_DATA_V5` : 24 octets.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DonneesCouleur {
    version: u32,
    taille: u16,
    pub commande: u8,
    _reserve: u8,
    pub format: u8,
    pub colorimetrie: u8,
    pub plage: u8,
    pub bits: u32,
    pub politique: u32,
    pub profondeur: u32,
}

pub const COULEUR_LIRE: u8 = 1;
pub const COULEUR_ECRIRE: u8 = 2;
pub const COULEUR_POSSIBLE: u8 = 3;
pub const PLAGE_COMPLETE: u8 = 0;
pub const PLAGE_LIMITEE: u8 = 1;
pub const PLAGE_AUTO: u8 = 0xFF;
pub const POLITIQUE_UTILISATEUR: u32 = 0;
pub const POLITIQUE_MEILLEURE_QUALITE: u32 = 1;

impl DonneesCouleur {
    #[must_use]
    pub fn nouvelles(commande: u8) -> Self {
        Self {
            version: 0x0005_0018,
            taille: 24,
            commande,
            _reserve: 0,
            format: 0,
            colorimetrie: 0,
            plage: 0,
            bits: 0,
            politique: 0,
            profondeur: 0,
        }
    }
}

/// Une session sur la base des réglages du pilote, ouverte sur le profil global ; refermée avec elle.
pub struct Session {
    nvapi: &'static Nvapi,
    session: Poignee,
    profil: Poignee,
}

impl Session {
    /// # Errors
    /// Le pilote refuse d'ouvrir ou de charger ses réglages.
    pub fn ouvrir() -> Result<Self, String> {
        let nvapi = Nvapi::ouvrir()?;
        // SAFETY : signature du SDK pour NvAPI_DRS_CreateSession.
        let creer: unsafe extern "C" fn(*mut Poignee) -> i32 = unsafe { nvapi.fonction(CREER_SESSION) }?;
        // SAFETY : signature du SDK pour NvAPI_DRS_LoadSettings.
        let charger: unsafe extern "C" fn(Poignee) -> i32 = unsafe { nvapi.fonction(CHARGER) }?;
        // SAFETY : signature du SDK pour NvAPI_DRS_GetCurrentGlobalProfile.
        let global: unsafe extern "C" fn(Poignee, *mut Poignee) -> i32 =
            unsafe { nvapi.fonction(PROFIL_GLOBAL) }?;
        let mut session = std::ptr::null_mut();
        // SAFETY : pointeur vers une poignée locale.
        let statut = unsafe { creer(&raw mut session) };
        nvapi.controler(statut, "ouverture de session")?;
        let mut ouverte = Self {
            nvapi,
            session,
            profil: std::ptr::null_mut(),
        };
        // SAFETY : session ouverte ci-dessus.
        let statut = unsafe { charger(ouverte.session) };
        nvapi.controler(statut, "chargement des réglages")?;
        // SAFETY : session chargée, pointeur vers un champ local.
        let statut = unsafe { global(ouverte.session, &raw mut ouverte.profil) };
        nvapi.controler(statut, "profil global")?;
        if ouverte.profil.is_null() {
            return Err("profil global introuvable".to_owned());
        }
        Ok(ouverte)
    }

    #[must_use]
    pub fn nvapi(&self) -> &'static Nvapi {
        self.nvapi
    }

    /// La session et le profil global, pour les appels d'écriture.
    #[must_use]
    pub fn poignees(&self) -> (Poignee, Poignee) {
        (self.session, self.profil)
    }

    /// # Errors
    /// Le pilote refuse, ou le réglage n'est pas un entier.
    pub fn lire(&self, identifiant: u32) -> Result<ValeurPilote, String> {
        // SAFETY : NvAPI_DRS_GetSetting(session, profil, identifiant, réglage).
        let lire: unsafe extern "C" fn(Poignee, Poignee, u32, *mut ReglageNatif) -> i32 =
            unsafe { self.nvapi.fonction(LIRE_REGLAGE) }?;
        let mut natif = ReglageNatif::vide();
        // SAFETY : session et profil valides, structure versionnée de la taille attendue.
        let statut = unsafe { lire(self.session, self.profil, identifiant, &raw mut *natif) };
        if statut == REGLAGE_INTROUVABLE {
            return Ok(ValeurPilote::default());
        }
        self.nvapi.controler(statut, "lecture d'un réglage")?;
        if natif.mot(RANG_GENRE) != GENRE_ENTIER {
            return Err(format!("Réglage 0x{identifiant:08X} d'un type inattendu."));
        }
        Ok(ValeurPilote {
            valeur: Some(natif.mot(RANG_VALEUR)),
            choisie: natif.mot(RANG_PREDEFINI) == 0,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY : NvAPI_DRS_DestroySession(session).
        let detruire: Result<unsafe extern "C" fn(Poignee) -> i32, _> =
            unsafe { self.nvapi.fonction(DETRUIRE_SESSION) };
        if let Ok(detruire) = detruire {
            // SAFETY : session ouverte par `ouvrir`, détruite une seule fois.
            let _ = unsafe { detruire(self.session) };
        }
    }
}

/// L'état G-SYNC d'un écran ; `None` si le pilote ne sait pas répondre.
#[must_use]
pub fn lire_vrr(sortie: &str) -> Option<EtatVrr> {
    #[repr(C)]
    struct Vrr {
        version: u32,
        bits: u32,
        reserve: [u32; 4],
    }
    let nvapi = Nvapi::ouvrir().ok()?;
    let identifiant = nvapi.identifiant_d_ecran(sortie).ok()?;
    // SAFETY : NvAPI_Disp_GetVRRInfo(identifiant, NV_GET_VRR_INFO_V1).
    let lire: unsafe extern "C" fn(u32, *mut Vrr) -> i32 = unsafe { nvapi.fonction(ETAT_VRR) }.ok()?;
    let mut vrr = Vrr {
        version: 0x0001_0018,
        bits: 0,
        reserve: [0; 4],
    };
    // SAFETY : structure versionnée de 24 octets.
    (unsafe { lire(identifiant, &raw mut vrr) } == 0).then_some(EtatVrr {
        actif: vrr.bits & 0x1 != 0,
        possible: vrr.bits & 0x2 != 0,
        demande: vrr.bits & 0x4 != 0,
        en_cours: vrr.bits & 0x10 != 0,
    })
}

/// Les couleurs envoyées à un écran, telles que le pilote les donne.
///
/// # Errors
/// Pilote injoignable ou écran qu'il ne pilote pas.
pub fn lire_donnees_couleur(sortie: &str) -> Result<DonneesCouleur, String> {
    let nvapi = Nvapi::ouvrir()?;
    let identifiant = nvapi.identifiant_d_ecran(sortie)?;
    // SAFETY : NvAPI_Disp_ColorControl(identifiant, NV_COLOR_DATA_V5).
    let controle: unsafe extern "C" fn(u32, *mut DonneesCouleur) -> i32 =
        unsafe { nvapi.fonction(COULEURS) }?;
    let mut donnees = DonneesCouleur::nouvelles(COULEUR_LIRE);
    // SAFETY : structure versionnée de 24 octets ; la commande est une lecture.
    let statut = unsafe { controle(identifiant, &raw mut donnees) };
    nvapi.controler(statut, "lecture des couleurs")?;
    Ok(donnees)
}

/// # Errors
/// Comme [`lire_donnees_couleur`].
pub fn lire_couleurs(sortie: &str) -> Result<Couleurs, String> {
    let donnees = lire_donnees_couleur(sortie)?;
    Ok(Couleurs {
        politique: if donnees.politique == POLITIQUE_UTILISATEUR {
            Politique::Utilisateur
        } else {
            Politique::Pilote
        },
        plage: match donnees.plage {
            PLAGE_COMPLETE => Plage::Complete,
            PLAGE_LIMITEE => Plage::Limitee,
            _ => Plage::Auto,
        },
        rgb: donnees.format == 0,
    })
}

/// Ce que le pilote dit pendant l'analyse. Rien n'est modifié.
#[must_use]
pub(crate) fn analyser(ecrans: &[Ecran]) -> PiloteNvidia {
    if let Err(erreur) = Nvapi::ouvrir() {
        return PiloteNvidia {
            erreur: Some(erreur),
            ..PiloteNvidia::default()
        };
    }
    PiloteNvidia {
        erreur: None,
        // Une lecture d'essai dans le profil global.
        erreur_reglages: Session::ouvrir().and_then(|s| s.lire(drs::VSYNC)).err(),
        ecrans: ecrans
            .iter()
            .filter(|e| relie_a_nvidia(e))
            .map(|e| EcranNvidia {
                sortie: e.sortie.clone(),
                vrr: lire_vrr(&e.sortie),
                couleurs: lire_couleurs(&e.sortie).ok(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_structures_ont_la_taille_que_le_sdk_annonce() {
        assert_eq!(size_of::<ReglageNatif>(), 12_320);
        assert_eq!(VERSION_DU_REGLAGE & 0xFFFF, 12_320);
        assert_eq!(size_of::<DonneesCouleur>(), 24);
        assert_eq!(std::mem::offset_of!(DonneesCouleur, format), 8);
        assert_eq!(std::mem::offset_of!(DonneesCouleur, bits), 12);
        assert_eq!(std::mem::offset_of!(DonneesCouleur, profondeur), 20);
    }

    #[test]
    fn un_reglage_entier_range_ses_champs_a_leur_place() {
        let natif = ReglageNatif::entier(drs::MODE_VRR, 2);
        assert_eq!(natif.mot(0), 0x0001_3020);
        assert_eq!((natif.mot(1025), natif.mot(2055)), (drs::MODE_VRR, 2));
    }
}
