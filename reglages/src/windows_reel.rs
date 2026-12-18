//! Le vrai Windows. Chaque appel passe ici ; aucun réglage n'y est décidé.
//!
//! L'appli tourne en administrateur : les programmes sont lancés depuis `System32` par chemin complet, avec un
//! environnement réduit au nécessaire, jamais celui de l'utilisateur.

// Tout ce module appelle l'API de Windows : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le
// rend sûr.
#![allow(unsafe_code)]

use std::borrow::Cow;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Graphics::Gdi::{
    CDS_TEST, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, SYSTEM_POWER_STATUS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETMOUSE, SPI_SETCLIENTAREAANIMATION, SPI_SETMOUSE, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{GUID, HSTRING, PCWSTR};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_SET_VALUE, RegType};
use winreg::{RegKey, RegValue};
use wmi::{Variant, WMIConnection};

use aria_pc::charge::{Fabricant, LimiteDeCharge};
use aria_pc::pilote::{Couleurs, EtatVrr, Plage, Politique, ValeurPilote};

use crate::gpu::Gpu;
use crate::systeme::{Donnee, Issue, Ruche, Systeme};
use crate::windows_gpu::CarteReelle;
use crate::windows_pilote;

/// Aucune fenêtre de console pour les programmes lancés.
const SANS_FENETRE: u32 = 0x0800_0000;
/// « Gestion de l'alimentation du processeur » et « État minimal du processeur ».
const SOUS_GROUPE: GUID = GUID::from_u128(0x5453_3251_82be_4824_96c1_47b6_0b74_0d00);
const ETAT_MINIMAL: GUID = GUID::from_u128(0x893d_ee8e_2bef_41e0_89c6_b55d_0929_964c);

windows::core::link!("powrprof.dll" "system" fn PowerGetEffectiveOverlayScheme(overlay: *mut GUID) -> u32);
windows::core::link!("powrprof.dll" "system" fn PowerSetActiveOverlayScheme(overlay: GUID) -> u32);

/// Le compte dont le processus élevé sert l'interface : sa ruche est alors « l'utilisateur ».
static COMPTE_SERVI: OnceLock<String> = OnceLock::new();

/// Dans le processus élevé seulement : les réglages du compte s'écrivent sous `HKEY_USERS\<sid>`, qui n'est pas son
/// `HKEY_CURRENT_USER` quand un autre administrateur a donné l'accord.
pub fn servir_le_compte(sid: &str) {
    let _ = COMPTE_SERVI.set(sid.to_owned());
}

/// La racine et le chemin d'une clé.
fn situer<'a>(ruche: Ruche, cle: &'a str) -> (RegKey, Cow<'a, str>) {
    match (ruche, COMPTE_SERVI.get()) {
        (Ruche::Utilisateur, Some(sid)) => (RegKey::predef(HKEY_USERS), format!(r"{sid}\{cle}").into()),
        (Ruche::Utilisateur, None) => (RegKey::predef(HKEY_CURRENT_USER), cle.into()),
        (Ruche::Machine, _) => (RegKey::predef(HKEY_LOCAL_MACHINE), cle.into()),
    }
}

fn accepte(code: u32, quoi: &str) -> Issue {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{quoi} refusé par Windows (code {code})."))
    }
}

fn guid(texte: &str) -> Issue<GUID> {
    let hexa: String = texte.chars().filter(|c| *c != '-').collect();
    u128::from_str_radix(&hexa, 16)
        .ok()
        .filter(|_| hexa.len() == 32)
        .map(GUID::from_u128)
        .ok_or_else(|| format!("Identifiant invalide : {texte}"))
}

fn texte_guid(g: GUID) -> String {
    let hexa = format!("{:032x}", g.to_u128());
    let partie = |de: usize, a: usize| hexa.get(de..a).unwrap_or_default();
    format!(
        "{}-{}-{}-{}-{}",
        partie(0, 8),
        partie(8, 12),
        partie(12, 16),
        partie(16, 20),
        partie(20, 32)
    )
}

fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain([0]).collect()
}

fn system32() -> Issue<PathBuf> {
    aria_pc::inventaire::system32().ok_or_else(|| "Le dossier de Windows est introuvable.".to_owned())
}

fn dossier_windows() -> Issue<PathBuf> {
    system32()?
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| "Le dossier de Windows est introuvable.".to_owned())
}

/// Un programme de Windows, avec un environnement que l'utilisateur ne peut pas avoir préparé.
fn programme(chemin: PathBuf) -> Issue<Command> {
    let windows = dossier_windows()?;
    let system32 = system32()?;
    let mut commande = Command::new(chemin);
    commande
        .env_clear()
        .env("SystemRoot", &windows)
        .env("windir", &windows)
        .env("PATH", &system32)
        .creation_flags(SANS_FENETRE)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Ok(commande)
}

/// Lance un programme de `System32` et attend sa réussite, une minute au plus.
pub(crate) fn executer(nom: &str, arguments: &[&str]) -> Issue {
    let mut enfant = programme(system32()?.join(nom))?
        .args(arguments)
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("{nom} n'a pas pu être lancé : {e}"))?;
    let limite = Instant::now() + Duration::from_secs(60);
    loop {
        match enfant.try_wait() {
            Ok(Some(etat)) if etat.success() => return Ok(()),
            Ok(Some(etat)) => {
                return Err(format!("{nom} a refusé (code {}).", etat.code().unwrap_or(-1)));
            }
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = enfant.kill();
                let _ = enfant.wait();
                return Err(format!("{nom} ne répond pas."));
            }
        }
    }
}

/// Lance un programme de `System32` qui travaille longtemps et rend le code de sortie. Chaque ligne que le programme
/// écrit (DISM sépare ses progressions par des retours chariot) passe par `au_fil` ; au-delà de `delai`, il est arrêté.
pub(crate) fn lancer_en_continu(
    nom: &str,
    arguments: &[&str],
    delai: Duration,
    au_fil: &mut dyn FnMut(&str),
) -> Issue<i32> {
    let chemin = system32()?.join(nom);
    lancer_un_chemin_en_continu(programme(chemin)?, nom, arguments, delai, au_fil)
}

/// Un programme qui a besoin du profil de la personne (winget : ses réglages, son dossier temporaire) : l'environnement
/// reste réduit, mais ces dossiers sont demandés à Windows et non repris de l'environnement du processus.
pub(crate) fn programme_du_profil(chemin: PathBuf) -> Issue<Command> {
    let mut commande = programme(chemin)?;
    let local = aria_pc::inventaire::donnees_locales()
        .ok_or_else(|| "Le profil de la personne est introuvable.".to_owned())?;
    let profil = aria_pc::inventaire::profil_utilisateur()
        .ok_or_else(|| "Le profil de la personne est introuvable.".to_owned())?;
    let roaming = local
        .parent()
        .map(|p| p.join("Roaming"))
        .unwrap_or_else(|| profil.join(r"AppData\Roaming"));
    commande
        .env("LOCALAPPDATA", &local)
        .env("APPDATA", roaming)
        .env("USERPROFILE", &profil)
        .env("TEMP", local.join("Temp"))
        .env("TMP", local.join("Temp"));
    if let Some(donnees) = aria_pc::inventaire::donnees_communes() {
        commande.env("ProgramData", donnees);
    }
    if let Some(programmes) = aria_pc::inventaire::programmes() {
        commande.env("ProgramFiles", programmes);
    }
    Ok(commande)
}

/// Lance une commande déjà préparée et en lit la sortie ligne à ligne (voir `lancer_en_continu`).
pub(crate) fn lancer_un_chemin_en_continu(
    mut commande: Command,
    nom: &str,
    arguments: &[&str],
    delai: Duration,
    au_fil: &mut dyn FnMut(&str),
) -> Issue<i32> {
    use std::io::Read;
    use std::sync::mpsc;

    let mut enfant = commande
        .args(arguments)
        .spawn()
        .map_err(|e| format!("{nom} n'a pas pu être lancé : {e}"))?;
    let mut sortie = enfant
        .stdout
        .take()
        .ok_or_else(|| format!("{nom} : sortie indisponible."))?;
    let (envoyer, recevoir) = mpsc::channel::<String>();
    // La sortie se lit à côté : un tuyau plein bloquerait le programme.
    let lecteur = std::thread::spawn(move || {
        let mut tampon = [0_u8; 4096];
        let mut ligne: Vec<u8> = Vec::new();
        while let Ok(lus) = sortie.read(&mut tampon) {
            if lus == 0 {
                break;
            }
            for octet in tampon.iter().take(lus) {
                if matches!(octet, b'\r' | b'\n') {
                    if !ligne.is_empty() {
                        let _ = envoyer.send(String::from_utf8_lossy(&ligne).into_owned());
                        ligne.clear();
                    }
                } else if ligne.len() < 4096 {
                    ligne.push(*octet);
                }
            }
        }
        if !ligne.is_empty() {
            let _ = envoyer.send(String::from_utf8_lossy(&ligne).into_owned());
        }
    });
    let limite = Instant::now() + delai;
    let code = loop {
        while let Ok(ligne) = recevoir.try_recv() {
            au_fil(&ligne);
        }
        match enfant.try_wait() {
            Ok(Some(etat)) => break etat.code().unwrap_or(-1),
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = enfant.kill();
                let _ = enfant.wait();
                let _ = lecteur.join();
                return Err(format!("{nom} ne répond pas : arrêté après le délai."));
            }
        }
    };
    let _ = lecteur.join();
    while let Ok(ligne) = recevoir.try_recv() {
        au_fil(&ligne);
    }
    Ok(code)
}

/// La sortie d'un programme de `System32` qui réussit.
pub(crate) fn sortie_de(nom: &str, arguments: &[&str]) -> Issue<String> {
    let sortie = programme(system32()?.join(nom))?
        .args(arguments)
        .output()
        .map_err(|e| format!("{nom} n'a pas pu être lancé : {e}"))?;
    if !sortie.status.success() {
        return Err(format!("{nom} a refusé."));
    }
    Ok(String::from_utf8_lossy(&sortie.stdout).into_owned())
}

fn mode_courant(sortie: &[u16]) -> Issue<DEVMODEW> {
    let mut mode = DEVMODEW {
        dmSize: u16::try_from(size_of::<DEVMODEW>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY : nom terminé par un zéro, structure locale dont la taille est annoncée.
    let lu = unsafe { EnumDisplaySettingsW(PCWSTR(sortie.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) };
    lu.as_bool()
        .then_some(mode)
        .ok_or_else(|| "Écran introuvable (débranché ?).".to_owned())
}

fn parametre(
    action: windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_ACTION,
    valeur: *mut core::ffi::c_void,
    drapeaux: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    quoi: &str,
) -> Issue {
    // SAFETY : l'appelant passe un pointeur au format que l'action documente, valide pendant l'appel.
    unsafe { SystemParametersInfoW(action, 0, Some(valeur), drapeaux) }
        .map_err(|e| format!("{quoi} refusé par Windows : {e}"))
}

const DURABLE: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS =
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_UPDATEINIFILE.0 | SPIF_SENDCHANGE.0);

const RESTAURATION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
const FREQUENCE: &str = "SystemRestorePointCreationFrequency";

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct DemandeDePoint {
    description: String,
    restore_point_type: u32,
    event_type: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IssueDePoint {
    return_value: u32,
}

/// La classe WMI `SystemRestore` (son nom est celui de la structure).
#[derive(Deserialize)]
struct SystemRestore;

/// Un refus de WMI dit en clair : un code seul ne dit pas quoi faire.
fn motif_wmi(erreur: &wmi::WMIError) -> String {
    /// `WBEM_E_ACCESS_DENIED`.
    const ACCES_REFUSE: i32 = 0x8004_1003_u32.cast_signed();
    match erreur {
        wmi::WMIError::HResultError { hres } if *hres == ACCES_REFUSE => {
            "il faut les droits administrateur".to_owned()
        }
        autre => autre.to_string(),
    }
}

fn demander_un_point(description: &str) -> Issue<(bool, String)> {
    let connexion = WMIConnection::with_namespace_path(r"ROOT\DEFAULT").map_err(|e| motif_wmi(&e))?;
    let nom = format!("{description} ({})", aria_pc::diagnostic::maintenant().time());
    let issue: IssueDePoint = connexion
        .exec_class_method::<SystemRestore, _>(
            "CreateRestorePoint",
            DemandeDePoint {
                description: nom.clone(),
                // 12 : modification de réglages ; 100 : début d'une modification du système.
                restore_point_type: 12,
                event_type: 100,
            },
        )
        .map_err(|e| motif_wmi(&e))?;
    match issue.return_value {
        0 => {}
        1058 => {
            return Ok((
                false,
                "Point de restauration impossible : la protection du système est désactivée.".to_owned(),
            ));
        }
        code => {
            return Ok((
                false,
                format!("Point de restauration refusé par Windows (code {code})."),
            ));
        }
    }
    // Windows peut mettre quelques secondes à le faire paraître : on cherche ce point précis.
    for _ in 0..15 {
        let points: Vec<std::collections::HashMap<String, Variant>> = connexion
            .raw_query("SELECT Description FROM SystemRestore")
            .map_err(|e| e.to_string())?;
        if points
            .iter()
            .any(|p| matches!(p.get("Description"), Some(Variant::String(d)) if *d == nom))
        {
            return Ok((true, format!("Point de restauration Windows créé : « {nom} ».")));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok((
        false,
        format!("Windows a accepté la demande mais le point « {nom} » n'est pas encore visible."),
    ))
}

/// Windows lui-même.
#[derive(Debug, Default, Clone, Copy)]
pub struct Windows;

impl Systeme for Windows {
    fn lire(&self, r: Ruche, cle: &str, nom: &str) -> Option<Donnee> {
        let (racine, chemin) = situer(r, cle);
        let cle = racine.open_subkey(chemin.as_ref()).ok()?;
        let brute = cle.get_raw_value(nom).ok()?;
        match brute.vtype {
            RegType::REG_DWORD => cle.get_value::<u32, _>(nom).ok().map(Donnee::Mot),
            RegType::REG_QWORD => cle.get_value::<u64, _>(nom).ok().map(Donnee::Long),
            RegType::REG_SZ | RegType::REG_EXPAND_SZ => {
                cle.get_value::<String, _>(nom).ok().map(Donnee::Texte)
            }
            _ => Some(Donnee::Octets(brute.bytes.into_owned())),
        }
    }

    fn cle_existe(&self, r: Ruche, cle: &str) -> bool {
        let (racine, chemin) = situer(r, cle);
        racine.open_subkey(chemin.as_ref()).is_ok()
    }

    fn sous_cles(&self, r: Ruche, cle: &str) -> Vec<String> {
        let (racine, chemin) = situer(r, cle);
        racine
            .open_subkey(chemin.as_ref())
            .map(|c| c.enum_keys().filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    fn ecrire(&self, r: Ruche, cle: &str, nom: &str, valeur: &Donnee) -> Issue {
        let (racine, chemin) = situer(r, cle);
        let (cle, _) = racine
            .create_subkey(chemin.as_ref())
            .map_err(|e| format!("Registre inaccessible : {e}"))?;
        match valeur {
            Donnee::Mot(v) => cle.set_value(nom, v),
            Donnee::Long(v) => cle.set_value(nom, v),
            Donnee::Texte(v) => cle.set_value(nom, v),
            Donnee::Octets(v) => cle.set_raw_value(
                nom,
                &RegValue {
                    bytes: v.into(),
                    vtype: RegType::REG_BINARY,
                },
            ),
        }
        .map_err(|e| format!("Écriture refusée : {e}"))
    }

    fn effacer(&self, r: Ruche, cle: &str, nom: &str) -> Issue {
        let (racine, chemin) = situer(r, cle);
        let issue = racine
            .open_subkey_with_flags(chemin.as_ref(), KEY_SET_VALUE)
            .and_then(|c| c.delete_value(nom));
        match issue {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Suppression refusée : {e}")),
        }
    }

    fn plan_actif(&self) -> Issue<String> {
        let mut pointeur: *mut GUID = std::ptr::null_mut();
        // SAFETY : Windows alloue le GUID et le rend ; il est lu puis libéré ici.
        unsafe {
            let code = PowerGetActiveScheme(None, &mut pointeur);
            accepte(code.0, "La lecture du plan d'alimentation")?;
            // Un pointeur nul se lit comme « rien » : le GUID n'est copié que s'il existe.
            let plan = pointeur.as_ref().copied();
            if !pointeur.is_null() {
                LocalFree(Some(HLOCAL(pointeur.cast())));
            }
            plan.map(texte_guid)
                .ok_or_else(|| "La lecture du plan d'alimentation n'a rien rendu.".to_owned())
        }
    }

    fn activer_plan(&self, plan: &str) -> Issue {
        let plan = guid(plan)?;
        // SAFETY : GUID local, lu pendant l'appel.
        let code = unsafe { PowerSetActiveScheme(None, Some(&plan)) };
        accepte(code.0, "Le changement de plan d'alimentation")
    }

    fn plan_existe(&self, plan: &str) -> bool {
        self.etat_minimal(plan).is_ok()
    }

    fn etat_minimal(&self, plan: &str) -> Issue<u32> {
        let plan = guid(plan)?;
        let mut valeur = 0;
        // SAFETY : GUID constants ou locaux, valeur locale.
        let code = unsafe {
            PowerReadACValueIndex(
                None,
                Some(&plan),
                Some(&SOUS_GROUPE),
                Some(&ETAT_MINIMAL),
                &mut valeur,
            )
        };
        accepte(code.0, "La lecture de l'état minimal du processeur").map(|()| valeur)
    }

    fn regler_etat_minimal(&self, plan: &str, pourcent: u32) -> Issue {
        let cible = guid(plan)?;
        // SAFETY : GUID constants ou locaux.
        let code = unsafe {
            PowerWriteACValueIndex(None, &cible, Some(&SOUS_GROUPE), Some(&ETAT_MINIMAL), pourcent)
        };
        accepte(code.0, "Le réglage de l'état minimal du processeur")?;
        // Un plan actif ne relit ses valeurs qu'en étant réactivé.
        if self.plan_actif()?.eq_ignore_ascii_case(plan) {
            self.activer_plan(plan)?;
        }
        Ok(())
    }

    fn mode_alimentation(&self) -> Issue<String> {
        let mut mode = GUID::zeroed();
        // SAFETY : GUID local rempli par Windows.
        let code = unsafe { PowerGetEffectiveOverlayScheme(&mut mode) };
        accepte(code, "La lecture du mode d'alimentation").map(|()| texte_guid(mode))
    }

    fn regler_mode_alimentation(&self, mode: &str) -> Issue {
        let mode = guid(mode)?;
        // SAFETY : GUID passé par valeur.
        let code = unsafe { PowerSetActiveOverlayScheme(mode) };
        accepte(code, "Le changement du mode d'alimentation")
    }

    fn sur_secteur(&self) -> bool {
        let mut etat = SYSTEM_POWER_STATUS::default();
        // SAFETY : structure locale remplie par Windows.
        unsafe { GetSystemPowerStatus(&mut etat) }.is_err() || etat.ACLineStatus != 0
    }

    fn souris(&self) -> Issue<[i32; 3]> {
        let mut valeurs = [0_i32; 3];
        parametre(
            SPI_GETMOUSE,
            valeurs.as_mut_ptr().cast(),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            "La lecture de la souris",
        )?;
        Ok(valeurs)
    }

    fn regler_souris(&self, mut valeurs: [i32; 3]) -> Issue {
        parametre(
            SPI_SETMOUSE,
            valeurs.as_mut_ptr().cast(),
            DURABLE,
            "Le réglage de la souris",
        )
    }

    fn animations(&self) -> Issue<bool> {
        let mut actives = 0_i32;
        parametre(
            SPI_GETCLIENTAREAANIMATION,
            (&raw mut actives).cast(),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            "La lecture des animations",
        )?;
        Ok(actives != 0)
    }

    fn regler_animations(&self, actives: bool) -> Issue {
        // Pour cette action, la valeur est passée dans le pointeur lui-même.
        let valeur = std::ptr::without_provenance_mut(usize::from(actives));
        parametre(
            SPI_SETCLIENTAREAANIMATION,
            valeur,
            DURABLE,
            "Le réglage des animations",
        )
    }

    fn frequence(&self, sortie: &str) -> Issue<u32> {
        mode_courant(&large(sortie)).map(|m| m.dmDisplayFrequency)
    }

    fn regler_frequence(&self, sortie: &str, hertz: u32) -> Issue {
        let sortie = large(sortie);
        let mut mode = mode_courant(&sortie)?;
        mode.dmDisplayFrequency = hertz;
        mode.dmFields = DM_DISPLAYFREQUENCY;
        // Essai d'abord : refusé par le pilote, rien n'est modifié.
        for drapeaux in [CDS_TEST, CDS_UPDATEREGISTRY] {
            // SAFETY : nom terminé par un zéro, mode local complet.
            let issue = unsafe {
                ChangeDisplaySettingsExW(PCWSTR(sortie.as_ptr()), Some(&mode), None, drapeaux, None)
            };
            if issue != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("{hertz} Hz refusé par le pilote (code {}).", issue.0));
            }
        }
        Ok(())
    }

    fn fichier_hibernation(&self) -> Option<u64> {
        let disque: String = system32().ok()?.to_str()?.chars().take(2).collect();
        std::fs::metadata(format!(r"{disque}\hiberfil.sys"))
            .ok()
            .map(|m| m.len())
    }

    fn regler_hibernation(&self, active: bool) -> Issue {
        executer("powercfg.exe", &["/hibernate", if active { "on" } else { "off" }])
    }

    fn commande_service(&self, arguments: &[&str]) -> Issue {
        executer("sc.exe", arguments)
    }

    fn retirer_paquet(&self, nom_complet: &str) -> Issue {
        let dit = |e: windows::core::Error| format!("Désinstallation refusée : {}", e.message());
        let issue = PackageManager::new()
            .and_then(|m| m.RemovePackageAsync(&HSTRING::from(nom_complet)))
            .map_err(dit)?
            .join()
            .map_err(dit)?;
        let erreur = issue
            .ErrorText()
            .map(|t| t.display().to_string())
            .unwrap_or_default();
        if erreur.is_empty() {
            Ok(())
        } else {
            Err(format!("Désinstallation refusée : {erreur}"))
        }
    }

    fn ouvrir_le_store(&self, requete: &str) -> Issue {
        let encodee: String = requete
            .bytes()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    char::from(c).to_string()
                } else {
                    format!("%{c:02X}")
                }
            })
            .collect();
        // L'Explorateur, déjà ouvert sans les droits de l'appli, suit l'adresse.
        Command::new(dossier_windows()?.join("explorer.exe"))
            .arg(format!("ms-windows-store://search/?query={encodee}"))
            .spawn()
            .map(drop)
            .map_err(|e| format!("Le Microsoft Store n'a pas pu être ouvert : {e}"))
    }

    fn recall_present(&self) -> bool {
        let lire = || -> Option<bool> {
            let connexion = WMIConnection::new().ok()?;
            let lignes: Vec<std::collections::HashMap<String, Variant>> = connexion
                .raw_query("SELECT InstallState FROM Win32_OptionalFeature WHERE Name = 'Recall'")
                .ok()?;
            Some(
                lignes
                    .iter()
                    .any(|l| matches!(l.get("InstallState"), Some(Variant::UI4(1) | Variant::I4(1)))),
            )
        };
        lire().unwrap_or(false)
    }

    fn limite_de_charge(&self, fabricant: Fabricant) -> Option<LimiteDeCharge> {
        aria_pc::charge::lire(fabricant)
    }

    fn ecrire_bios_dell(&self, attribut: &str, valeur: &str) -> Issue {
        let statut = appeler_le_bios(
            r"root\dcim\sysman\biosattributes",
            "BIOSAttributeInterface",
            "SetAttribute",
            "Status",
            vec![
                // Aucun mot de passe : type 0, et un octet nul comme le fait l'exemple de Dell.
                ("SecType", Variant::UI4(0)),
                ("SecHndCount", Variant::UI4(0)),
                ("SecHandle", Variant::Array(vec![Variant::UI1(0)])),
                ("AttributeName", Variant::String(attribut.to_owned())),
                ("AttributeValue", Variant::String(valeur.to_owned())),
            ],
        )?;
        if statut == 0 {
            Ok(())
        } else {
            Err(format!(
                "Le BIOS Dell a refusé {attribut} = {valeur} (code {statut})."
            ))
        }
    }

    fn ecrire_bios_hp(&self, valeur: &str) -> Issue {
        let ecrire = |mot_de_passe: Option<&str>| {
            let mut entrees = vec![
                ("Name", Variant::String("Battery Health Manager".to_owned())),
                ("Value", Variant::String(valeur.to_owned())),
            ];
            if let Some(m) = mot_de_passe {
                entrees.push(("Password", Variant::String(m.to_owned())));
            }
            appeler_le_bios(
                r"root\HP\InstrumentedBIOS",
                "HP_BIOSSettingInterface",
                "SetBIOSSetting",
                "Return",
                entrees,
            )
        };
        let mut code = ecrire(None)?;
        // Certains BIOS exigent le paramètre, même vide, sous la forme que HP documente.
        if code == 5 {
            code = ecrire(Some("<utf-16/>"))?;
        }
        let motif = match code {
            0 => return Ok(()),
            1 => "non pris en charge",
            3 => "délai dépassé",
            5 => "paramètre invalide",
            6 => "accès refusé",
            _ => "échec",
        };
        Err(format!(
            "Le BIOS HP a refusé « {valeur} » ({motif}, code {code})."
        ))
    }

    fn pilote_lire(&self, identifiant: u32) -> Issue<ValeurPilote> {
        aria_pc::nvapi::Session::ouvrir()?.lire(identifiant)
    }

    fn pilote_ecrire(&self, identifiant: u32, valeur: u32) -> Issue {
        windows_pilote::ecrire(identifiant, valeur)
    }

    fn pilote_retablir(&self, identifiant: u32) -> Issue {
        windows_pilote::retablir(identifiant)
    }

    fn vrr(&self, sortie: &str) -> Option<EtatVrr> {
        aria_pc::nvapi::lire_vrr(sortie)
    }

    fn couleurs(&self, sortie: &str) -> Issue<Couleurs> {
        aria_pc::nvapi::lire_couleurs(sortie)
    }

    fn regler_couleurs(&self, sortie: &str, politique: Politique, plage: Plage) -> Issue {
        windows_pilote::regler_couleurs(sortie, politique, plage)
    }

    fn gpu(&self) -> Option<Box<dyn Gpu>> {
        CarteReelle::ouvrir().map(|c| Box::new(c) as Box<dyn Gpu>)
    }

    fn point_de_restauration(&self, description: &str) -> (bool, String) {
        // Windows refuse un second point en moins de 24 h : la limite est levée le temps de l'appel, puis remise.
        let avant = self.lire(Ruche::Machine, RESTAURATION, FREQUENCE);
        let leve = self.ecrire(Ruche::Machine, RESTAURATION, FREQUENCE, &Donnee::Mot(0));
        let issue = demander_un_point(description);
        if leve.is_ok() {
            let _ = match &avant {
                Some(valeur) => self.ecrire(Ruche::Machine, RESTAURATION, FREQUENCE, valeur),
                None => self.effacer(Ruche::Machine, RESTAURATION, FREQUENCE),
            };
        }
        issue.unwrap_or_else(|e| (false, format!("Point de restauration impossible : {e}")))
    }
}

/// Appelle la méthode d'écriture d'un BIOS et rend son code de retour.
fn appeler_le_bios(
    espace: &str,
    classe: &str,
    methode: &str,
    retour: &str,
    entrees: Vec<(&str, Variant)>,
) -> Issue<i64> {
    let absent = |e: wmi::WMIError| format!("Interface de réglage du BIOS indisponible : {}", motif_wmi(&e));
    let wmi = WMIConnection::with_namespace_path(espace).map_err(absent)?;
    let instance = wmi
        .exec_query(format!("SELECT * FROM {classe}"))
        .map_err(absent)?
        .next()
        .ok_or("Interface de réglage du BIOS introuvable.")?
        .map_err(absent)?;
    let signature = wmi
        .get_object(classe)
        .and_then(|c| c.get_method(methode))
        .map_err(absent)?
        .ok_or("Méthode d'écriture du BIOS introuvable.")?;
    let arguments = signature.spawn_instance().map_err(absent)?;
    for (nom, valeur) in entrees {
        arguments.put_property(nom, valeur).map_err(absent)?;
    }
    let sortie = wmi
        .exec_method(instance.path().map_err(absent)?, methode, Some(&arguments))
        .map_err(absent)?
        .ok_or("Le BIOS n'a rien répondu.")?;
    match sortie.get_property(retour).map_err(absent)? {
        Variant::I4(code) => Ok(code.into()),
        Variant::UI4(code) => Ok(code.into()),
        autre => Err(format!("Réponse inattendue du BIOS : {autre:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_acces_refuse_dit_quoi_faire() {
        let refus = wmi::WMIError::HResultError {
            hres: 0x8004_1003_u32.cast_signed(),
        };
        assert_eq!(motif_wmi(&refus), "il faut les droits administrateur");
        let autre = wmi::WMIError::HResultError { hres: 5 };
        assert_ne!(motif_wmi(&autre), "il faut les droits administrateur");
    }

    #[test]
    fn un_identifiant_fait_l_aller_retour() {
        let texte = "381b4222-f694-41f0-9685-ff5bb260df2e";
        assert_eq!(texte_guid(guid(texte).unwrap()), texte);
        assert!(guid("381b4222").is_err());
        assert!(guid("zzzzzzzz-f694-41f0-9685-ff5bb260df2e").is_err());
    }

    /// Sur la vraie machine, en lecture seule : `cargo test -p aria-reglages -- --ignored --nocapture`.
    #[test]
    #[ignore = "lit les réglages de ce PC, sans rien changer"]
    fn le_plan_des_reglages_de_ce_pc() {
        let profil = aria_pc::inventaire::collecter().unwrap();
        let reglages = crate::catalogue::catalogue(&profil, &Windows, std::path::Path::new("."));
        for ligne in crate::moteur::planifier(&reglages, &Windows) {
            let r = ligne.resume();
            println!(
                "[{}] {:?} · {} : {} -> {}{}{}",
                if r.a_changer { "à changer" } else { "   -     " },
                r.categorie,
                r.nom,
                r.actuelle.unwrap_or_default(),
                r.cible.unwrap_or_default(),
                r.sans_objet
                    .map(|s| format!(" (sans objet : {s})"))
                    .unwrap_or_default(),
                r.erreur.map(|e| format!(" ERREUR {e}")).unwrap_or_default(),
            );
        }
    }
}
