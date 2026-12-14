//! Windows, la machine, son micrologiciel, ses protections et sa batterie.

use windows::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{FIRMWARE_TYPE, GetFirmwareType, GetSystemDirectoryW};
use windows::Win32::System::TpmBaseServices::{TPM_DEVICE_INFO, Tbsi_GetDeviceInfo};
use windows::core::PCWSTR;

use super::registre;
use super::wmi::{self, CIMV2, MATERIEL};
use crate::lecture;
use crate::profil::{
    Batterie, Demarrage, EtatWindows, GenreMachine, Machine, Micrologiciel, ProfilPareFeu, Protections,
    Systeme,
};

const VERSION_WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

pub(super) fn windows() -> Result<Systeme, String> {
    let lignes = wmi::lire(
        CIMV2,
        "SELECT Caption, Version, BuildNumber FROM Win32_OperatingSystem",
    )?;
    let ligne = lignes.first().ok_or("Windows ne se décrit pas.")?;
    Ok(Systeme {
        nom: ligne.texte("Caption").replace("Microsoft ", ""),
        // « 24H2 », « 25H2 » : seulement dans le registre.
        version_affichee: registre::texte(VERSION_WINDOWS, "DisplayVersion").unwrap_or_default(),
        version: ligne.texte("Version"),
        build: ligne.texte("BuildNumber").parse().unwrap_or(0),
    })
}

/// Le type de boîtier (codes SMBIOS) passe avant la batterie : un onduleur USB en paraît une.
fn genre(boitiers: &[i64], batterie: bool) -> GenreMachine {
    const PORTABLES: [i64; 11] = [8, 9, 10, 11, 12, 14, 18, 21, 30, 31, 32];
    const FIXES: [i64; 11] = [3, 4, 5, 6, 7, 13, 15, 16, 24, 35, 36];
    if boitiers.iter().any(|b| PORTABLES.contains(b)) {
        GenreMachine::Portable
    } else if boitiers.iter().any(|b| FIXES.contains(b)) || !batterie {
        GenreMachine::Fixe
    } else {
        GenreMachine::Portable
    }
}

pub(super) fn machine() -> Result<Machine, String> {
    let systeme = wmi::lire(CIMV2, "SELECT Manufacturer, Model FROM Win32_ComputerSystem")?;
    let boitiers: Vec<i64> = wmi::lire(CIMV2, "SELECT ChassisTypes FROM Win32_SystemEnclosure")?
        .iter()
        .flat_map(|l| l.entiers("ChassisTypes"))
        .collect();
    let batterie = !wmi::lire(CIMV2, "SELECT DeviceID FROM Win32_Battery")?.is_empty();
    let premier = systeme.first();
    Ok(Machine {
        fabricant: premier.map(|l| l.texte("Manufacturer")).unwrap_or_default(),
        modele: premier.map(|l| l.texte("Model")).unwrap_or_default(),
        genre: genre(&boitiers, batterie),
        batterie,
    })
}

#[allow(unsafe_code)]
fn demarrage() -> Demarrage {
    let mut genre = FIRMWARE_TYPE::default();
    // SAFETY : pointeur vers une valeur locale.
    match unsafe { GetFirmwareType(&mut genre) } {
        Ok(()) if genre.0 == 1 => Demarrage::Ancien,
        Ok(()) if genre.0 == 2 => Demarrage::Uefi,
        _ => Demarrage::Inconnu,
    }
}

/// (prêt, version) ; aucun TPM visible veut dire absent ou désactivé. WMI, plus précis, demande les droits ; sans eux,
/// le service TPM de Windows répond.
fn tpm(avis: &mut Vec<String>) -> (Option<bool>, Option<String>) {
    match wmi::lire(
        r"ROOT\CIMV2\Security\MicrosoftTpm",
        "SELECT IsEnabled_InitialValue, IsActivated_InitialValue, SpecVersion FROM Win32_Tpm",
    ) {
        Ok(lignes) => {
            let Some(tpm) = lignes.first() else {
                return (Some(false), None);
            };
            let pret = tpm.vrai("IsEnabled_InitialValue") == Some(true)
                && tpm.vrai("IsActivated_InitialValue") == Some(true);
            // « 2.0, 0, 1.59 » → « 2.0 ».
            let version = tpm
                .texte("SpecVersion")
                .split(',')
                .next()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned);
            (Some(pret), version)
        }
        Err(e) => tpm_du_service(service_tpm()).unwrap_or_else(|| {
            avis.push(format!("État du TPM illisible : {e}"));
            (None, None)
        }),
    }
}

/// La version du TPM que voit Windows (1 : 1.2, 2 : 2.0), ou son code d'erreur. Lisible sans les droits.
#[allow(unsafe_code)]
fn service_tpm() -> Result<u32, u32> {
    let mut info = TPM_DEVICE_INFO::default();
    let taille = u32::try_from(size_of::<TPM_DEVICE_INFO>()).unwrap_or(0);
    // SAFETY : la structure est locale, et sa taille est celle annoncée.
    let code = unsafe { Tbsi_GetDeviceInfo(taille, (&raw mut info).cast()) };
    if code == 0 { Ok(info.tpmVersion) } else { Err(code) }
}

/// Un TPM 2.0 que Windows voit est actif : désactivé dans le BIOS, il ne se montre pas. Un TPM 1.2 peut être présent
/// sans être prêt : on ne le dit pas. `None` : la réponse ne permet pas de conclure.
fn tpm_du_service(reponse: Result<u32, u32>) -> Option<(Option<bool>, Option<String>)> {
    const INTROUVABLE: u32 = 0x8028_400F;
    match reponse {
        Ok(2) => Some((Some(true), Some("2.0".to_owned()))),
        Ok(1) => Some((None, Some("1.2".to_owned()))),
        Err(INTROUVABLE) => Some((Some(false), None)),
        _ => None,
    }
}

fn virtualisation() -> Option<bool> {
    // Quand un hyperviseur tourne déjà (Hyper-V, WSL2, VBS…), le processeur se dit à tort « désactivé ».
    let hyperviseur = wmi::lire(CIMV2, "SELECT HypervisorPresent FROM Win32_ComputerSystem")
        .ok()
        .and_then(|l| l.first().and_then(|l| l.vrai("HypervisorPresent")));
    if hyperviseur == Some(true) {
        return Some(true);
    }
    wmi::lire(CIMV2, "SELECT VirtualizationFirmwareEnabled FROM Win32_Processor")
        .ok()?
        .first()?
        .vrai("VirtualizationFirmwareEnabled")
}

/// Intégrité de la mémoire (HVCI) : lue pour information, jamais modifiée.
fn integrite_memoire() -> Option<bool> {
    let services = wmi::lire(
        r"ROOT\Microsoft\Windows\DeviceGuard",
        "SELECT SecurityServicesRunning FROM Win32_DeviceGuard",
    );
    if let Ok(lignes) = services
        && let Some(ligne) = lignes.first()
    {
        // 2 : l'intégrité de la mémoire est en cours d'exécution.
        return Some(ligne.entiers("SecurityServicesRunning").contains(&2));
    }
    registre::entier(
        r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
        "Enabled",
    )
    .map(|v| v == 1)
}

pub(super) fn micrologiciel(avis: &mut Vec<String>) -> Micrologiciel {
    let (tpm_pret, tpm_version) = tpm(avis);
    Micrologiciel {
        demarrage: demarrage(),
        secure_boot: registre::entier(
            r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
            "UEFISecureBootEnabled",
        )
        .map(|v| v == 1),
        tpm_pret,
        tpm_version,
        virtualisation: virtualisation(),
        integrite_memoire: integrite_memoire(),
    }
}

/// `Program Files`, demandé à Windows : jamais pris dans une variable d'environnement, que tout programme de
/// l'utilisateur peut changer.
#[must_use]
pub fn programmes() -> Option<std::path::PathBuf> {
    dossier_connu(&windows::Win32::UI::Shell::FOLDERID_ProgramFiles)
}

/// Le dossier `ProgramData`, demandé à Windows : une variable d'environnement se détourne sans droits.
#[must_use]
pub fn donnees_communes() -> Option<std::path::PathBuf> {
    dossier_connu(&windows::Win32::UI::Shell::FOLDERID_ProgramData)
}

/// `%LOCALAPPDATA%` de la personne, demandé à Windows.
#[must_use]
pub fn donnees_locales() -> Option<std::path::PathBuf> {
    dossier_connu(&windows::Win32::UI::Shell::FOLDERID_LocalAppData)
}

/// Le dossier de Windows (`C:\Windows`), demandé à Windows.
#[must_use]
pub fn dossier_windows() -> Option<std::path::PathBuf> {
    dossier_connu(&windows::Win32::UI::Shell::FOLDERID_Windows)
}

/// Le profil de la personne (`C:\Users\nom`), demandé à Windows.
#[must_use]
pub fn profil_utilisateur() -> Option<std::path::PathBuf> {
    dossier_connu(&windows::Win32::UI::Shell::FOLDERID_Profile)
}

#[allow(unsafe_code)]
fn dossier_connu(dossier: &windows::core::GUID) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};

    // SAFETY : Windows alloue le chemin ; il est copié puis libéré ici.
    unsafe {
        let chemin = SHGetKnownFolderPath(dossier, KF_FLAG_DEFAULT, None).ok()?;
        let texte = chemin.to_string().ok();
        CoTaskMemFree(Some(chemin.0.cast_const().cast()));
        texte.map(std::path::PathBuf::from)
    }
}

/// Le dossier `System32`, demandé à Windows, pour la même raison.
#[must_use]
#[allow(unsafe_code)]
pub fn system32() -> Option<std::path::PathBuf> {
    let mut tampon = [0_u16; 260];
    // SAFETY : la tranche donne sa taille à Windows.
    let longueur = unsafe { GetSystemDirectoryW(Some(&mut tampon)) } as usize;
    let chemin = tampon.get(..longueur).filter(|c| !c.is_empty())?;
    Some(String::from_utf16_lossy(chemin).into())
}

#[allow(unsafe_code)]
fn volume_systeme(racine: &str) -> Option<String> {
    let racine: Vec<u16> = racine.encode_utf16().chain([0]).collect();
    let mut nom = [0_u16; 64];
    // SAFETY : racine terminée par un zéro, tampon dont la taille est donnée.
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(racine.as_ptr()), &mut nom) }.ok()?;
    let fin = nom.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(nom.get(..fin)?))
}

pub(super) fn etat() -> EtatWindows {
    let disque: String = system32()
        .and_then(|d| d.to_str().map(|d| d.chars().take(2).collect()))
        .unwrap_or_else(|| "C:".to_owned());
    let attendu = registre::existe(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
    ) || registre::existe(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
    );
    // La liste des disques protégés ne se lit pas sans droits : « on ne sait pas », jamais « désactivée ».
    const CLIENTS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SPP\Clients";
    let protection = volume_systeme(&format!("{disque}\\"))
        .filter(|_| registre::lisible(CLIENTS))
        .map(|volume| {
            let clients = registre::textes(CLIENTS, "{09F7EDC5-294E-4180-AF6A-FB0E6A0E9513}");
            lecture::volume_liste(&clients, &volume)
        });
    EtatWindows {
        redemarrage_attendu: Some(attendu),
        protection_systeme: protection,
        disque_systeme: disque,
    }
}

pub(super) fn protections() -> Protections {
    const STRATEGIE: &str = r"SOFTWARE\Policies\Microsoft\WindowsFirewall";
    const LOCAL: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";
    let pare_feu = [
        ("Domaine", "DomainProfile", "DomainProfile"),
        ("Privé", "PrivateProfile", "StandardProfile"),
        ("Public", "PublicProfile", "PublicProfile"),
    ]
    .map(|(nom, strategie, local)| ProfilPareFeu {
        nom: nom.to_owned(),
        actif: lecture::pare_feu_actif(
            registre::entier(&format!(r"{STRATEGIE}\{strategie}"), "EnableFirewall"),
            registre::entier(&format!(r"{LOCAL}\{local}"), "EnableFirewall"),
        ),
    })
    .to_vec();
    // Centre de sécurité absent ou illisible : rien à signaler.
    let pare_feu_tiers = wmi::lire(r"ROOT\SecurityCenter2", "SELECT displayName FROM FirewallProduct")
        .ok()
        .and_then(|l| l.iter().map(|l| l.texte("displayName")).find(|n| !n.is_empty()));
    Protections {
        pare_feu,
        pare_feu_tiers,
        // Lu à part : l'historique de Windows Update est lent.
        correctifs: None,
    }
}

/// La somme d'une capacité sur toutes les batteries.
fn capacite(classe: &str, propriete: &str) -> u64 {
    wmi::lire(MATERIEL, &format!("SELECT {propriete} FROM {classe}"))
        .map(|lignes| lignes.iter().map(|l| l.naturel(propriete)).sum())
        .unwrap_or(0)
}

/// Le PC tourne sur sa batterie : la carte y est bridée.
#[must_use]
pub fn sur_batterie() -> bool {
    charge_et_secteur().1 == Some(false)
}

#[allow(unsafe_code)]
fn charge_et_secteur() -> (Option<u32>, Option<bool>) {
    let mut courant = SYSTEM_POWER_STATUS::default();
    // SAFETY : structure locale remplie par Windows.
    if unsafe { GetSystemPowerStatus(&mut courant) }.is_err() {
        return (None, None);
    }
    let charge = (courant.BatteryLifePercent <= 100).then(|| courant.BatteryLifePercent.into());
    let secteur = match courant.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    (charge, secteur)
}

pub(super) fn batterie() -> Option<Batterie> {
    let mut origine = capacite("BatteryStaticData", "DesignedCapacity");
    let mut pleine = capacite("BatteryFullChargedCapacity", "FullChargedCapacity");
    // Valeurs absentes ou incohérentes (certains fabricants) : pas de santé, le reste s'affiche quand même.
    if origine == 0 || pleine == 0 || pleine > origine.saturating_mul(13) / 10 {
        (origine, pleine) = (0, 0);
    }
    let (charge, secteur) = charge_et_secteur();
    // Classe absente : les cycles ne sont pas rapportés.
    let cycles = wmi::lire(MATERIEL, "SELECT CycleCount FROM BatteryCycleCount")
        .ok()
        .and_then(|l| l.iter().map(|l| l.petit("CycleCount")).max())
        .filter(|c| *c > 0);
    (origine > 0 || charge.is_some()).then_some(Batterie {
        capacite_origine: origine,
        capacite_pleine: pleine,
        charge,
        secteur,
        cycles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_boitier_passe_avant_la_batterie() {
        assert_eq!(genre(&[3], true), GenreMachine::Fixe);
        assert_eq!(genre(&[10], false), GenreMachine::Portable);
        assert_eq!(genre(&[1], true), GenreMachine::Portable);
        assert_eq!(genre(&[], false), GenreMachine::Fixe);
    }

    #[test]
    fn le_service_tpm_dit_la_version_ou_l_absence_et_rien_de_plus() {
        assert_eq!(tpm_du_service(Ok(2)), Some((Some(true), Some("2.0".to_owned()))));
        assert_eq!(tpm_du_service(Ok(1)), Some((None, Some("1.2".to_owned()))));
        assert_eq!(tpm_du_service(Err(0x8028_400F)), Some((Some(false), None)));
        assert_eq!(tpm_du_service(Ok(0)), None);
        assert_eq!(tpm_du_service(Err(5)), None);
    }
}
