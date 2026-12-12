//! La carte mère, le processeur, les cartes graphiques et la mémoire.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

use super::registre;
use super::systeme::system32;
use super::wmi::{self, CIMV2};
use crate::lecture;
use crate::profil::{Barrette, CarteGraphique, CarteMere, Constructeur, LienNvidia, Processeur};

const PROCESSEUR: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
const CARTES: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
/// Aucune fenêtre de console pour les programmes lancés.
const SANS_FENETRE: u32 = 0x0800_0000;

pub(super) fn carte_mere() -> Result<CarteMere, String> {
    let carte = wmi::lire(CIMV2, "SELECT Manufacturer, Product FROM Win32_BaseBoard")?;
    let bios = wmi::lire(CIMV2, "SELECT SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS")?;
    let (carte, bios) = (carte.first(), bios.first());
    Ok(CarteMere {
        fabricant: carte.map(|l| l.texte("Manufacturer")).unwrap_or_default(),
        produit: carte.map(|l| l.texte("Product")).unwrap_or_default(),
        bios_version: bios.map(|l| l.texte("SMBIOSBIOSVersion")).unwrap_or_default(),
        bios_date: bios.and_then(|l| lecture::date_wmi(&l.texte("ReleaseDate"))),
    })
}

/// Les enregistrements « un par cœur » de Windows, en octets.
#[allow(unsafe_code)]
fn coeurs() -> Vec<u8> {
    let mut taille = 0_u32;
    // SAFETY : sans tampon, Windows ne fait qu'écrire la taille nécessaire.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut taille) };
    // Des mots de 8 octets : le tampon est aligné pour les structures que Windows y range.
    let mut tampon = vec![0_u64; (taille as usize).div_ceil(8)];
    if tampon.is_empty() {
        return Vec::new();
    }
    let debut = tampon
        .as_mut_ptr()
        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    // SAFETY : tampon d'au moins `taille` octets.
    let lu = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, Some(debut), &mut taille) };
    if lu.is_err() {
        return Vec::new();
    }
    tampon
        .iter()
        .flat_map(|mot| mot.to_le_bytes())
        .take(taille as usize)
        .collect()
}

pub(super) fn processeur() -> Result<Processeur, String> {
    let lignes = wmi::lire(
        CIMV2,
        "SELECT Name, Manufacturer, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed FROM Win32_Processor",
    )?;
    let premier = lignes.first().ok_or("Aucun processeur annoncé.")?;
    let (coeurs_performants, coeurs_economes) = lecture::types_de_coeurs(&coeurs());
    Ok(Processeur {
        nom: premier.texte("Name"),
        fabricant: premier.texte("Manufacturer"),
        // La somme, s'il y a plusieurs processeurs.
        coeurs: lignes.iter().map(|l| l.petit("NumberOfCores")).sum(),
        fils: lignes.iter().map(|l| l.petit("NumberOfLogicalProcessors")).sum(),
        frequence_max_mhz: premier.petit("MaxClockSpeed"),
        coeurs_performants,
        coeurs_economes,
        microcode: lecture::microcode(&registre::octets(PROCESSEUR, "Update Revision")),
        modele_cpuid: registre::texte(PROCESSEUR, "Identifier").and_then(|i| lecture::modele_cpuid(&i)),
    })
}

fn constructeur(identifiant: &str) -> Constructeur {
    let identifiant = identifiant.to_ascii_uppercase();
    if identifiant.contains("VEN_10DE") {
        Constructeur::Nvidia
    } else if identifiant.contains("VEN_1002") {
        Constructeur::Amd
    } else if identifiant.contains("VEN_8086") {
        Constructeur::Intel
    } else {
        Constructeur::Autre
    }
}

/// Un entier petit-boutiste de 8 ou 4 octets ; zéro sinon.
fn entier_des_octets(octets: &[u8]) -> u64 {
    if let Some(huit) = octets.first_chunk::<8>() {
        u64::from_le_bytes(*huit)
    } else if let Some(quatre) = octets.first_chunk::<4>() {
        u32::from_le_bytes(*quatre).into()
    } else {
        0
    }
}

/// La mémoire vidéo d'après le registre : celle de WMI est plafonnée à 4 Go.
fn vram_du_registre(identifiant: &str) -> u64 {
    let identifiant = identifiant.to_ascii_lowercase();
    registre::sous_cles(CARTES)
        .into_iter()
        .filter(|nom| nom.chars().all(|c| c.is_ascii_digit()))
        .map(|nom| format!(r"{CARTES}\{nom}"))
        .filter(|cle| {
            registre::texte(cle, "MatchingDeviceId")
                .is_some_and(|m| identifiant.starts_with(&m.to_ascii_lowercase()))
        })
        .find_map(|cle| {
            [
                "HardwareInformation.qwMemorySize",
                "HardwareInformation.MemorySize",
            ]
            .into_iter()
            .map(|nom| entier_des_octets(&registre::octets(&cle, nom)))
            .find(|taille| *taille > 0)
        })
        .unwrap_or(0)
}

pub(super) fn cartes_graphiques() -> Result<Vec<CarteGraphique>, String> {
    let lignes = wmi::lire(
        CIMV2,
        "SELECT Name, PNPDeviceID, DriverVersion, DriverDate, AdapterRAM FROM Win32_VideoController",
    )?;
    Ok(lignes
        .iter()
        .filter_map(|ligne| {
            let identifiant = ligne.texte("PNPDeviceID");
            // Les adaptateurs virtuels (bureau à distance, écrans virtuels) ne sont pas en PCI.
            if !identifiant.to_ascii_uppercase().starts_with(r"PCI\") {
                return None;
            }
            let constructeur = constructeur(&identifiant);
            let pilote = ligne.texte("DriverVersion");
            let vram = Some(vram_du_registre(&identifiant))
                .filter(|v| *v > 0)
                .unwrap_or_else(|| ligne.naturel("AdapterRAM"));
            Some(CarteGraphique {
                nom: ligne.texte("Name"),
                constructeur,
                vram_octets: vram,
                pilote_constructeur: (constructeur == Constructeur::Nvidia)
                    .then(|| lecture::version_nvidia(&pilote))
                    .flatten(),
                pilote,
                date_pilote: lecture::date_wmi(&ligne.texte("DriverDate")),
                identifiant,
            })
        })
        .collect())
}

/// Lance un programme de Windows sans fenêtre et rend sa sortie, s'il réussit dans le temps donné.
pub(super) fn sortie_de(programme: &Path, arguments: &[&str], attente: Duration) -> Option<String> {
    let mut enfant = Command::new(programme)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(SANS_FENETRE)
        .spawn()
        .ok()?;
    let mut sortie = enfant.stdout.take()?;
    // La sortie se lit à part : un programme bavard ne doit pas se bloquer sur un tuyau plein.
    let lecteur = std::thread::spawn(move || {
        let mut octets = Vec::new();
        sortie.read_to_end(&mut octets).ok().map(|_| octets)
    });
    let limite = Instant::now() + attente;
    let etat = loop {
        match enfant.try_wait() {
            Ok(Some(etat)) => break Some(etat),
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = enfant.kill();
                let _ = enfant.wait();
                break None;
            }
        }
    };
    let octets = lecteur.join().ok()??;
    etat.filter(std::process::ExitStatus::success)?;
    Some(String::from_utf8_lossy(&octets).into_owned())
}

pub(super) fn lien_nvidia(avis: &mut Vec<String>) -> Option<LienNvidia> {
    // Celui que le pilote range dans System32, et aucun autre.
    let Some(programme) = system32()
        .map(|d| d.join("nvidia-smi.exe"))
        .filter(|p| p.is_file())
    else {
        avis.push("nvidia-smi introuvable : lien PCIe et Resizable BAR non vérifiés.".to_owned());
        return None;
    };
    let attente = Duration::from_secs(10);
    let demander = |champs: &str| {
        let requete = format!("--query-gpu={champs}");
        sortie_de(&programme, &[&requete, "--format=csv,noheader,nounits"], attente)
    };
    const CHAMPS: &str =
        "pcie.link.gen.current,pcie.link.gen.max,pcie.link.width.current,pcie.link.width.max";
    // « gpumax » n'existe que sur les pilotes récents : on redemande sans.
    let Some(lien) = demander(&format!("{CHAMPS},pcie.link.gen.gpumax")).or_else(|| demander(CHAMPS)) else {
        avis.push("nvidia-smi n'a pas répondu : lien PCIe non vérifié.".to_owned());
        return None;
    };
    let [gen_actuelle, gen_max, largeur_actuelle, largeur_max, gen_carte] = lecture::lien_pcie(&lien);
    let memoire = sortie_de(&programme, &["-q", "-d", "MEMORY"], attente);
    Some(LienNvidia {
        gen_actuelle,
        gen_max,
        gen_carte,
        largeur_actuelle,
        largeur_max,
        bar1_mio: memoire.as_deref().map_or(0, lecture::bar1_mio),
    })
}

pub(super) fn memoire() -> Result<Vec<Barrette>, String> {
    let lignes = wmi::lire(
        CIMV2,
        "SELECT Manufacturer, PartNumber, Capacity, Speed, ConfiguredClockSpeed, SMBIOSMemoryType, DeviceLocator, BankLabel FROM Win32_PhysicalMemory",
    )?;
    Ok(lignes
        .iter()
        .map(|l| Barrette {
            fabricant: l.texte("Manufacturer"),
            reference: l.texte("PartNumber"),
            octets: l.naturel("Capacity"),
            vitesse_annoncee: l.petit("Speed"),
            vitesse_reglee: l.petit("ConfiguredClockSpeed"),
            type_smbios: l.petit("SMBIOSMemoryType"),
            emplacement: l.texte("DeviceLocator"),
            banque: l.texte("BankLabel"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_memoire_video_du_registre_se_lit_sur_4_ou_8_octets() {
        assert_eq!(entier_des_octets(&(16_u64 << 30).to_le_bytes()), 16 << 30);
        assert_eq!(entier_des_octets(&(2_u32 << 30).to_le_bytes()), 2 << 30);
        assert_eq!(entier_des_octets(&[1, 2]), 0);
    }
}
