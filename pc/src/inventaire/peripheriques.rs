//! Les périphériques branchés et les connexions réseau.

use std::time::Duration;

use super::materiel::sortie_de;
use super::systeme::system32;
use super::wmi::{self, CIMV2, RESEAU};
use crate::lecture;
use crate::profil::{AdaptateurReseau, GenreReseau, Peripheriques};

/// Les noms sans doublon ni vide, triés.
fn distincts(noms: impl Iterator<Item = String>) -> Vec<String> {
    let mut retenus: Vec<String> = noms.filter(|n| !n.is_empty()).collect();
    retenus.sort_by_key(|n| n.to_lowercase());
    retenus.dedup_by_key(|n| n.to_lowercase());
    retenus
}

/// Spouleur arrêté ou WMI indisponible : inconnu.
fn imprimantes() -> Option<Vec<String>> {
    let lignes = wmi::lire(CIMV2, "SELECT Name, PortName FROM Win32_Printer").ok()?;
    Some(distincts(lignes.iter().filter_map(|l| {
        let nom = l.texte("Name");
        lecture::imprimante_reelle(&nom, &l.texte("PortName")).then_some(nom)
    })))
}

pub(super) fn lire() -> Result<Peripheriques, String> {
    const MANETTE: [&str; 5] = [
        "game controller",
        "gamepad",
        "manette",
        "contrôleur de jeu",
        "controller",
    ];
    let appareils: Vec<(String, String)> = wmi::lire(
        CIMV2,
        "SELECT Name, PNPClass FROM Win32_PnPEntity WHERE Status = 'OK' AND (PNPClass = 'Mouse' OR PNPClass = 'Keyboard' OR PNPClass = 'XnaComposite' OR PNPClass = 'HIDClass')",
    )?
    .iter()
    .map(|l| (l.texte("Name"), l.texte("PNPClass")))
    .collect();
    let classe = |voulue: &'static str| {
        distincts(
            appareils
                .iter()
                .filter(move |(_, c)| c == voulue)
                .map(|(n, _)| n.clone()),
        )
    };
    let manettes = distincts(
        appareils
            .iter()
            .filter(|(nom, classe)| {
                let nom = nom.to_lowercase();
                classe == "XnaComposite" || (classe == "HIDClass" && MANETTE.iter().any(|m| nom.contains(m)))
            })
            .map(|(n, _)| n.clone()),
    );
    let audio = wmi::lire(CIMV2, "SELECT Name FROM Win32_SoundDevice WHERE Status = 'OK'")?;
    Ok(Peripheriques {
        souris: classe("Mouse"),
        claviers: classe("Keyboard"),
        manettes,
        audio: distincts(audio.iter().map(|l| l.texte("Name"))),
        imprimantes: imprimantes(),
    })
}

pub(super) fn reseau() -> Result<Vec<AdaptateurReseau>, String> {
    let mut adaptateurs: Vec<AdaptateurReseau> = wmi::lire(
        RESEAU,
        "SELECT Name, InterfaceDescription, NdisPhysicalMedium, Speed FROM MSFT_NetAdapter WHERE HardwareInterface = TRUE AND MediaConnectState = 1",
    )?
    .iter()
    .filter_map(|l| {
        let genre = match l.petit("NdisPhysicalMedium") {
            14 => GenreReseau::Ethernet,
            9 => GenreReseau::Wifi,
            _ => return None,
        };
        Some(AdaptateurReseau {
            nom: l.texte("Name"),
            description: l.texte("InterfaceDescription"),
            genre,
            bits_par_seconde: l.naturel("Speed"),
            ..AdaptateurReseau::default()
        })
    })
    .collect();
    // La norme et le signal Wi-Fi : seulement si une carte Wi-Fi est connectée.
    if adaptateurs.iter().any(|a| a.genre == GenreReseau::Wifi)
        && let Some(netsh) = system32().map(|d| d.join("netsh.exe"))
        && let Some(sortie) = sortie_de(&netsh, &["wlan", "show", "interfaces"], Duration::from_secs(5))
    {
        let (norme, signal) = lecture::wifi(&sortie);
        for adaptateur in adaptateurs.iter_mut().filter(|a| a.genre == GenreReseau::Wifi) {
            adaptateur.norme_wifi.clone_from(&norme);
            adaptateur.signal_wifi = signal;
        }
    }
    adaptateurs.sort_by_key(|a| a.genre == GenreReseau::Wifi);
    Ok(adaptateurs)
}
