//! Les disques, leurs lettres et ce qu'ils disent de leur santé.

use std::collections::HashMap;

use super::wmi::{self, Ligne, STOCKAGE};
use crate::lecture;
use crate::profil::{Bus, Disque, Support};

/// Une température plausible ; 0 veut dire « non fournie » sur beaucoup de disques.
fn temperature(valeur: u64) -> Option<u32> {
    u32::try_from(valeur).ok().filter(|t| (1..120).contains(t))
}

/// Les compteurs de fiabilité par disque ; absents, la santé ne s'affiche pas.
fn compteurs() -> HashMap<String, Ligne> {
    wmi::lire(
        STOCKAGE,
        "SELECT DeviceId, Wear, Temperature, TemperatureMax, PowerOnHours FROM MSFT_StorageReliabilityCounter",
    )
    .unwrap_or_default()
    .into_iter()
    .map(|l| (l.texte("DeviceId"), l))
    .collect()
}

pub(super) fn disques() -> Result<Vec<Disque>, String> {
    let mut lettres: HashMap<u32, Vec<char>> = HashMap::new();
    for partition in wmi::lire(STOCKAGE, "SELECT DiskNumber, DriveLetter FROM MSFT_Partition")? {
        if let Some(lettre) = partition.lettre("DriveLetter") {
            lettres
                .entry(partition.petit("DiskNumber"))
                .or_default()
                .push(lettre.to_ascii_uppercase());
        }
    }
    let sante = compteurs();
    let mut disques: Vec<Disque> = wmi::lire(
        STOCKAGE,
        "SELECT DeviceId, FriendlyName, MediaType, BusType, Size FROM MSFT_PhysicalDisk",
    )?
    .iter()
    .map(|d| {
        let identifiant = d.texte("DeviceId");
        let numero = identifiant.parse().unwrap_or(0);
        let compteurs = sante.get(&identifiant);
        let mut lettres = lettres.get(&numero).cloned().unwrap_or_default();
        lettres.sort_unstable();
        Disque {
            numero,
            modele: d.texte("FriendlyName"),
            support: match d.petit("MediaType") {
                3 => Support::DisqueDur,
                4 => Support::Ssd,
                _ => Support::Inconnu,
            },
            bus: match d.petit("BusType") {
                17 => Bus::Nvme,
                11 => Bus::Sata,
                7 => Bus::Usb,
                8 => Bus::Raid,
                _ => Bus::Autre,
            },
            octets: d.naturel("Size"),
            lettres,
            usure_pourcent: compteurs.and_then(|c| c.entier("Wear")).and_then(lecture::usure),
            temperature: compteurs.and_then(|c| temperature(c.naturel("Temperature"))),
            heures: compteurs.map(|c| c.naturel("PowerOnHours")).filter(|h| *h > 0),
            temperature_max: compteurs.and_then(|c| temperature(c.naturel("TemperatureMax"))),
        }
    })
    .collect();
    disques.sort_by_key(|d| d.numero);
    Ok(disques)
}
