//! Où sont les jeux (Steam, Epic, Xbox) et la place libre sur le disque de Windows. Lecture seule.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::PCWSTR;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use crate::lecture;
use crate::profil::{BibliothequeDeJeux, Disque, EspaceDisque};

/// Un fichier de lanceur plus gros n'est pas lu.
const TAILLE_MAX: u64 = 1024 * 1024;

/// Le texte d'un fichier d'un lanceur, borné : l'utilisateur, ou un autre programme, peut y écrire ce qu'il veut.
fn lire(chemin: &Path) -> Option<String> {
    let mut texte = String::new();
    fs::File::open(chemin)
        .ok()?
        .take(TAILLE_MAX)
        .read_to_string(&mut texte)
        .ok()?;
    Some(texte)
}

fn steam() -> Vec<String> {
    let Some(dossier) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .ok()
        .and_then(|c| c.get_value::<String, _>("SteamPath").ok())
        // La valeur est au choix de l'utilisateur : jamais un partage réseau, l'appli tournant en administrateur.
        .filter(|d| lecture::chemin_local(d))
    else {
        return Vec::new();
    };
    let liste = PathBuf::from(dossier.replace('/', "\\"))
        .join("steamapps")
        .join("libraryfolders.vdf");
    lire(&liste)
        .map(|t| lecture::chemins_steam(&t))
        .unwrap_or_default()
}

/// Un manifeste « .item » (JSON) par jeu installé.
fn epic(disque: &str) -> Vec<String> {
    let dossier = PathBuf::from(format!(
        r"{disque}\ProgramData\Epic\EpicGamesLauncher\Data\Manifests"
    ));
    let Ok(entrees) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    entrees
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
        .filter_map(|p| {
            let manifeste: serde_json::Value = serde_json::from_str(&lire(&p)?).ok()?;
            let chemin = manifeste.get("InstallLocation")?.as_str()?;
            (!chemin.is_empty()).then(|| chemin.to_owned())
        })
        .collect()
}

/// Xbox et Game Pass : un dossier « XboxGames » à la racine d'un lecteur.
fn xbox(disques: &[Disque]) -> Vec<String> {
    disques
        .iter()
        .flat_map(|d| &d.lettres)
        .map(|l| format!(r"{l}:\XboxGames"))
        .filter(|c| Path::new(c).is_dir())
        .collect()
}

pub(super) fn bibliotheques(disque_systeme: &str, disques: &[Disque]) -> Vec<BibliothequeDeJeux> {
    [
        ("Steam", steam()),
        ("Epic", epic(disque_systeme)),
        ("Xbox", xbox(disques)),
    ]
    .into_iter()
    .flat_map(|(lanceur, chemins)| {
        chemins.into_iter().map(move |chemin| BibliothequeDeJeux {
            lanceur: lanceur.to_owned(),
            chemin,
        })
    })
    .collect()
}

#[allow(unsafe_code)]
pub(super) fn espace(disque: &str) -> Option<EspaceDisque> {
    let racine: Vec<u16> = format!("{disque}\\").encode_utf16().chain([0]).collect();
    let (mut libre, mut total) = (0_u64, 0_u64);
    // SAFETY : racine terminée par un zéro, pointeurs vers des entiers locaux.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(racine.as_ptr()), Some(&mut libre), Some(&mut total), None) }.ok()?;
    Some(EspaceDisque { libre, total })
}
