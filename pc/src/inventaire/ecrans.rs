//! Les écrans : modes d'affichage, nom commercial, type de connexion et HDR.

// Tout ce module appelle les API d'affichage de Windows : l'exception `unsafe` vaut pour lui entier, et chaque bloc
// dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::collections::HashMap;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_MIRRORING_DRIVER,
    DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE,
    EnumDisplayDevicesW, EnumDisplaySettingsW,
};
use windows::core::PCWSTR;

use super::wmi::{self, MATERIEL};
use crate::lecture;
use crate::profil::{Connexion, Ecran};

/// Windows 11 : distingue le HDR de la gamme étendue et donne le mode actif. Absente de la crate `windows`.
const COULEUR_AVANCEE_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);

#[repr(C)]
struct CouleurAvancee2 {
    entete: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    valeur: u32,
    encodage: i32,
    bits_par_canal: u32,
    mode_actif: i32,
}

#[derive(Clone, Copy, Default)]
struct Lien {
    connexion: Connexion,
    hdr_possible: Option<bool>,
    hdr_actif: Option<bool>,
}

/// Un texte UTF-16 terminé par un zéro.
fn texte(unites: &[u16]) -> String {
    let fin = unites.iter().position(|c| *c == 0).unwrap_or(unites.len());
    String::from_utf16_lossy(unites.get(..fin).unwrap_or_default())
}

fn entete<T>(
    genre: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    carte: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: genre,
        size: u32::try_from(size_of::<T>()).unwrap_or(0),
        adapterId: carte,
        id,
    }
}

/// Connexion et HDR de chaque sortie active (`\\.\DISPLAY1`).
fn liens() -> Option<HashMap<String, Lien>> {
    let (mut chemins_n, mut modes_n) = (0_u32, 0_u32);
    // SAFETY : pointeurs vers des entiers locaux.
    unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut chemins_n, &mut modes_n) }
        .ok()
        .ok()?;
    let mut chemins = vec![DISPLAYCONFIG_PATH_INFO::default(); chemins_n as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_n as usize];
    // SAFETY : les deux tableaux ont les tailles annoncées.
    unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut chemins_n,
            chemins.as_mut_ptr(),
            &mut modes_n,
            modes.as_mut_ptr(),
            None,
        )
    }
    .ok()
    .ok()?;
    let mut liens = HashMap::new();
    for chemin in chemins.iter().take(chemins_n as usize) {
        let (source_carte, source_id) = (chemin.sourceInfo.adapterId, chemin.sourceInfo.id);
        let (carte, id) = (chemin.targetInfo.adapterId, chemin.targetInfo.id);
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: entete::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                source_carte,
                source_id,
            ),
            ..Default::default()
        };
        // SAFETY : la structure commence par son en-tête, qui donne sa taille.
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut source.header) } != 0 {
            continue;
        }
        let sortie = texte(&source.viewGdiDeviceName);
        if sortie.is_empty() {
            continue;
        }
        let mut cible = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: entete::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
                DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                carte,
                id,
            ),
            ..Default::default()
        };
        // SAFETY : idem.
        let technologie = if unsafe { DisplayConfigGetDeviceInfo(&raw mut cible.header) } == 0 {
            cible.outputTechnology.0
        } else {
            chemin.targetInfo.outputTechnology.0
        };
        let (hdr_possible, hdr_actif) = hdr(carte, id);
        liens.entry(sortie).or_insert(Lien {
            connexion: lecture::connexion(technologie),
            hdr_possible,
            hdr_actif,
        });
    }
    Some(liens)
}

fn hdr(carte: LUID, id: u32) -> (Option<bool>, Option<bool>) {
    let mut recente = CouleurAvancee2 {
        entete: entete::<CouleurAvancee2>(COULEUR_AVANCEE_2, carte, id),
        valeur: 0,
        encodage: 0,
        bits_par_canal: 0,
        mode_actif: 0,
    };
    // SAFETY : structure au format documenté, en-tête en tête, taille annoncée.
    if unsafe { DisplayConfigGetDeviceInfo(&raw mut recente.entete) } == 0 {
        return lecture::hdr(recente.valeur, recente.mode_actif);
    }
    let mut ancienne = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: entete::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            carte,
            id,
        ),
        ..Default::default()
    };
    // SAFETY : idem.
    if unsafe { DisplayConfigGetDeviceInfo(&raw mut ancienne.header) } != 0 {
        return (None, None);
    }
    // SAFETY : l'union est un entier de 32 bits, que Windows vient de remplir.
    lecture::hdr_ancien(unsafe { ancienne.Anonymous.value })
}

/// Les noms commerciaux des écrans, par identifiant matériel (« GSM5B7F »).
fn noms_commerciaux(avis: &mut Vec<String>) -> HashMap<String, String> {
    let lignes = match wmi::lire(
        MATERIEL,
        "SELECT InstanceName, UserFriendlyName FROM WmiMonitorID",
    ) {
        Ok(lignes) => lignes,
        Err(e) => {
            avis.push(format!("Noms commerciaux des écrans indisponibles : {e}"));
            return HashMap::new();
        }
    };
    lignes
        .iter()
        .filter_map(|ligne| {
            // « DISPLAY\GSM5B7F\5&…&UID4353_0 ».
            let identifiant = ligne
                .texte("InstanceName")
                .split('\\')
                .nth(1)?
                .to_ascii_uppercase();
            let unites: Vec<u16> = ligne
                .entiers("UserFriendlyName")
                .into_iter()
                .map_while(|c| u16::try_from(c).ok())
                .collect();
            let nom = texte(&unites).trim().to_owned();
            (!nom.is_empty()).then_some((identifiant, nom))
        })
        .collect()
}

/// Le n-ième périphérique d'affichage : une carte (`parent` nul) ou un écran d'une carte.
fn peripherique(parent: PCWSTR, rang: u32) -> Option<DISPLAY_DEVICEW> {
    let mut appareil = DISPLAY_DEVICEW {
        cb: u32::try_from(size_of::<DISPLAY_DEVICEW>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY : structure locale dont la taille est annoncée ; `parent` est nul ou terminé par un zéro.
    unsafe { EnumDisplayDevicesW(parent, rang, &mut appareil, 0) }
        .as_bool()
        .then_some(appareil)
}

fn mode(sortie: PCWSTR, rang: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW {
        dmSize: u16::try_from(size_of::<DEVMODEW>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY : structure locale dont la taille est annoncée ; nom terminé par un zéro.
    unsafe { EnumDisplaySettingsW(sortie, rang, &mut mode) }
        .as_bool()
        .then_some(mode)
}

pub(super) fn lire(avis: &mut Vec<String>) -> Vec<Ecran> {
    let noms = noms_commerciaux(avis);
    let liens = liens().unwrap_or_else(|| {
        avis.push("Connexion et HDR des écrans illisibles.".to_owned());
        HashMap::new()
    });
    let mut ecrans = Vec::new();
    for rang in 0.. {
        let Some(carte) = peripherique(PCWSTR::null(), rang) else {
            break;
        };
        let drapeaux = carte.StateFlags;
        if (drapeaux & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP).0 == 0
            || (drapeaux & DISPLAY_DEVICE_MIRRORING_DRIVER).0 != 0
        {
            continue;
        }
        let sortie = PCWSTR(carte.DeviceName.as_ptr());
        let Some(courant) = mode(sortie, ENUM_CURRENT_SETTINGS) else {
            continue;
        };
        // Tous les modes : la fréquence maximale à la résolution en cours, et la résolution native.
        let (largeur, hauteur) = (courant.dmPelsWidth, courant.dmPelsHeight);
        let mut frequence_max = courant.dmDisplayFrequency;
        let mut native = (largeur, hauteur);
        let surface = |(l, h): (u32, u32)| u64::from(l) * u64::from(h);
        for autre in (0..).map_while(|m| mode(sortie, ENUM_DISPLAY_SETTINGS_MODE(m))) {
            if (autre.dmPelsWidth, autre.dmPelsHeight) == (largeur, hauteur) {
                frequence_max = frequence_max.max(autre.dmDisplayFrequency);
            }
            if surface((autre.dmPelsWidth, autre.dmPelsHeight)) > surface(native) {
                native = (autre.dmPelsWidth, autre.dmPelsHeight);
            }
        }
        let nom_sortie = texte(&carte.DeviceName);
        let moniteur = peripherique(sortie, 0);
        // « MONITOR\GSM5B7F\{…}\0003 » → « GSM5B7F ».
        let commercial = moniteur.as_ref().and_then(|m| {
            let identifiant = texte(&m.DeviceID).split('\\').nth(1)?.to_ascii_uppercase();
            noms.get(&identifiant).cloned()
        });
        let nom = commercial
            .or_else(|| moniteur.map(|m| texte(&m.DeviceString)))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Écran inconnu".to_owned());
        let lien = liens.get(&nom_sortie).copied().unwrap_or_default();
        ecrans.push(Ecran {
            sortie: nom_sortie,
            nom,
            carte: texte(&carte.DeviceString),
            principal: (drapeaux & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0,
            largeur,
            hauteur,
            frequence: courant.dmDisplayFrequency,
            frequence_max,
            largeur_native: native.0,
            hauteur_native: native.1,
            connexion: lien.connexion,
            hdr_possible: lien.hdr_possible,
            hdr_actif: lien.hdr_actif,
        });
    }
    ecrans
}
