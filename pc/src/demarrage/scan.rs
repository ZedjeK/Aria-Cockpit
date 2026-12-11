//! La lecture de ce qui se lance à l'ouverture de session. Rien n'est modifié. Les chemins viennent du registre de
//! l'utilisateur : seuls ceux d'un disque de ce PC sont ouverts.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::{
    FOLDERID_CommonStartup, FOLDERID_Startup, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SHLoadIndirectString,
};
use windows::core::{PCWSTR, w};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::*;
use crate::lecture::chemin_local;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const MANIFESTE_MAX: u64 = 4 * 1024 * 1024;

fn ruche(source: Source) -> RegKey {
    RegKey::predef(if source.pour_tous() {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    })
}

fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain([0]).collect()
}

fn jusqu_au_zero(unites: &[u16]) -> String {
    let fin = unites.iter().position(|c| *c == 0).unwrap_or(unites.len());
    String::from_utf16_lossy(unites.get(..fin).unwrap_or_default())
}

#[allow(unsafe_code)]
fn developper(texte: &str) -> String {
    let source = large(texte);
    let mut tampon = vec![0_u16; 2048];
    // SAFETY : source terminée par un zéro ; la tranche donne sa taille.
    let longueur = unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut tampon)) };
    if longueur == 0 || longueur as usize > tampon.len() {
        texte.to_owned()
    } else {
        jusqu_au_zero(&tampon)
    }
}

/// Une chaîne des informations de version, dans la langue du fichier.
#[allow(unsafe_code)]
fn chaine_de_version(bloc: &[u8], langue: u32, nom: &str) -> Option<String> {
    let chemin = large(&format!(
        r"\StringFileInfo\{:04x}{:04x}\{nom}",
        langue & 0xFFFF,
        langue >> 16
    ));
    let mut pointeur = std::ptr::null_mut();
    let mut longueur = 0_u32;
    // SAFETY : bloc rempli par GetFileVersionInfoW ; chemin terminé par un zéro.
    let trouve = unsafe {
        VerQueryValueW(
            bloc.as_ptr().cast(),
            PCWSTR(chemin.as_ptr()),
            &mut pointeur,
            &mut longueur,
        )
    };
    if !trouve.as_bool() || longueur == 0 {
        return None;
    }
    // SAFETY : Windows rend un pointeur dans `bloc` vers `longueur` unités UTF-16.
    let unites = unsafe { std::slice::from_raw_parts(pointeur.cast::<u16>(), longueur as usize) };
    let texte = jusqu_au_zero(unites).trim().to_owned();
    (!texte.is_empty()).then_some(texte)
}

/// (description, éditeur) inscrits dans un exécutable.
#[allow(unsafe_code)]
fn version(chemin: &str) -> (Option<String>, Option<String>) {
    let large_chemin = large(chemin);
    // SAFETY : chemin terminé par un zéro.
    let taille = unsafe { GetFileVersionInfoSizeW(PCWSTR(large_chemin.as_ptr()), None) };
    if taille == 0 || taille > 4 * 1024 * 1024 {
        return (None, None);
    }
    let mut bloc = vec![0_u8; taille as usize];
    // SAFETY : tampon de la taille annoncée.
    let lu = unsafe {
        GetFileVersionInfoW(
            PCWSTR(large_chemin.as_ptr()),
            None,
            taille,
            bloc.as_mut_ptr().cast(),
        )
    };
    if lu.is_err() {
        return (None, None);
    }
    let mut pointeur = std::ptr::null_mut();
    let mut longueur = 0_u32;
    // SAFETY : bloc rempli ci-dessus.
    let trouve = unsafe {
        VerQueryValueW(
            bloc.as_ptr().cast(),
            w!(r"\VarFileInfo\Translation"),
            &mut pointeur,
            &mut longueur,
        )
    };
    // Windows rend un pointeur DANS `bloc` : un pointeur nul ou hors du bloc n'est pas lu.
    let debut = bloc.as_ptr() as usize;
    let dans_le_bloc = !pointeur.is_null()
        && (pointeur as usize)
            .checked_sub(debut)
            .and_then(|decalage| decalage.checked_add(4))
            .is_some_and(|fin| fin <= bloc.len());
    let langue = if trouve.as_bool() && longueur >= 4 && dans_le_bloc {
        // SAFETY : au moins quatre octets, dans `bloc` (vérifié ci-dessus) ; lecture sans contrainte d'alignement.
        unsafe { pointeur.cast::<u32>().read_unaligned() }
    } else {
        // Anglais des États-Unis, page de code Unicode.
        0x04B0_0409
    };
    (
        chaine_de_version(&bloc, langue, "FileDescription"),
        chaine_de_version(&bloc, langue, "CompanyName"),
    )
}

/// La version la plus récente du programme derrière un lanceur Squirrel (`app-1.2.3\nom`).
fn cible_squirrel(commande: &str) -> Option<String> {
    let nom = programme_squirrel(commande)?;
    let racine = Path::new(executable(commande)?).parent()?;
    if !racine.to_str().is_some_and(chemin_local) {
        return None;
    }
    let numeros = |d: &str| -> Vec<u64> { d.split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    fs::read_dir(racine)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let dossier = e.file_name().into_string().ok()?;
            let version = numeros(dossier.strip_prefix("app-")?);
            let cible = e.path().join(nom);
            cible.is_file().then_some((version, cible))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, cible)| cible.to_string_lossy().into_owned())
}

/// (nom à montrer, éditeur) d'après l'exécutable réellement lancé.
fn decrire(nom: &str, commande: &str) -> (String, Option<String>) {
    let lanceur = executable(commande).map(str::to_owned);
    let derriere_un_lanceur = programme_squirrel(commande).is_some();
    let hebergee = bibliotheque_hebergee(commande)
        .filter(|h| chemin_local(h) && Path::new(h).is_file())
        .map(str::to_owned);
    let Some(cible) = hebergee
        .or_else(|| cible_squirrel(commande))
        .or_else(|| lanceur.clone())
        .filter(|c| chemin_local(c) && Path::new(c).is_file())
    else {
        return (nom.to_owned(), None);
    };
    let (description, editeur) = version(&cible);
    // Programme introuvable derrière le lanceur : la description de celui-ci (« Update ») ne dit rien.
    let seulement_le_lanceur = derriere_un_lanceur && lanceur.as_deref() == Some(cible.as_str());
    let affiche = description
        .filter(|d| !seulement_le_lanceur && d.len() >= 3 && !d.eq_ignore_ascii_case(fichier(&cible)))
        .unwrap_or_else(|| nom.to_owned());
    (affiche, editeur)
}

fn approuve_dans(source: Source, nom: &str) -> bool {
    let valeur = ruche(source)
        .open_subkey(format!(r"{APPROUVES}\{}", source.approbation()))
        .ok()
        .and_then(|c| c.get_raw_value(nom).ok());
    approuve(valeur.as_ref().map(|v| v.bytes.as_ref()))
}

fn cles_run(source: Source) -> Vec<Programme> {
    let chemin = if source == Source::Machine32 { RUN32 } else { RUN };
    let Ok(cle) = ruche(source).open_subkey(chemin) else {
        return Vec::new();
    };
    cle.enum_values()
        .filter_map(Result::ok)
        .filter(|(nom, _)| !nom.is_empty())
        .filter_map(|(nom, _)| {
            let commande = developper(&cle.get_value::<String, _>(&nom).ok()?);
            let (affiche, editeur) = decrire(&nom, &commande);
            Some(Programme {
                source,
                actif: approuve_dans(source, &nom),
                nom,
                commande,
                affiche,
                editeur,
            })
        })
        .collect()
}

#[allow(unsafe_code)]
fn dossier_de_demarrage(source: Source) -> Option<PathBuf> {
    let identifiant = if source == Source::DossierUtilisateur {
        &FOLDERID_Startup
    } else {
        &FOLDERID_CommonStartup
    };
    // SAFETY : Windows alloue le chemin ; il est copié puis libéré ici.
    unsafe {
        let chemin = SHGetKnownFolderPath(identifiant, KF_FLAG_DEFAULT, None).ok()?;
        let texte = chemin.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(chemin.0.cast_const().cast()));
        texte.map(PathBuf::from)
    }
}

fn dossier(source: Source) -> Vec<Programme> {
    let Some(entrees) = dossier_de_demarrage(source).and_then(|d| fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    entrees
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let nom = e.file_name().into_string().ok()?;
            if nom.eq_ignore_ascii_case("desktop.ini") {
                return None;
            }
            let affiche = e.path().file_stem()?.to_string_lossy().into_owned();
            Some(Programme {
                source,
                actif: approuve_dans(source, &nom),
                commande: e.path().to_string_lossy().into_owned(),
                nom,
                affiche,
                editeur: None,
            })
        })
        .collect()
}

#[allow(unsafe_code)]
fn ressource(complet: &str, paquet: &str, valeur: &str) -> Option<String> {
    if valeur.is_empty() {
        return None;
    }
    if !valeur.starts_with("ms-resource:") {
        return Some(valeur.to_owned());
    }
    references_de_ressource(complet, paquet, valeur)
        .iter()
        .find_map(|reference| {
            let source = large(reference);
            let mut tampon = [0_u16; 512];
            // SAFETY : référence terminée par un zéro ; la tranche donne sa taille.
            unsafe { SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut tampon, None) }.ok()?;
            let texte = jusqu_au_zero(&tampon).trim().to_owned();
            (!texte.is_empty()).then_some(texte)
        })
}

/// Les paquets installés, par famille : (nom complet, dossier). Le paquet principal (sans « ressource ») d'abord.
fn paquets() -> BTreeMap<String, Vec<(String, String)>> {
    let chemin = format!(r"{MODELE}\Repository\Packages");
    let mut familles: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let Ok(cle) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(chemin) else {
        return familles;
    };
    for complet in cle.enum_keys().filter_map(Result::ok) {
        let Some(famille) = famille_de(&complet) else {
            continue;
        };
        let dossier = cle
            .open_subkey(&complet)
            .ok()
            .and_then(|c| c.get_value::<String, _>("PackageRootFolder").ok())
            .filter(|d| chemin_local(d));
        if let Some(dossier) = dossier {
            familles
                .entry(famille.to_ascii_lowercase())
                .or_default()
                .push((complet, dossier));
        }
    }
    for liste in familles.values_mut() {
        liste.sort_by_key(|(complet, _)| !complet.contains("__"));
    }
    familles
}

fn manifeste(dossier: &str) -> Option<String> {
    let mut texte = String::new();
    fs::File::open(Path::new(dossier).join("AppxManifest.xml"))
        .ok()?
        .take(MANIFESTE_MAX)
        .read_to_string(&mut texte)
        .ok()?;
    Some(texte)
}

fn mot(cle: &RegKey, nom: &str) -> Option<u32> {
    cle.get_value(nom).ok()
}

fn store() -> Vec<Programme> {
    let Ok(racine) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(TACHES_DU_STORE) else {
        return Vec::new();
    };
    let paquets = paquets();
    let mut programmes = Vec::new();
    for famille in racine.enum_keys().filter_map(Result::ok) {
        let Ok(cle_famille) = racine.open_subkey(&famille) else {
            continue;
        };
        let ouverte = cle_famille
            .open_subkey(r"HAM\AUI")
            .is_ok_and(|c| c.enum_keys().next().is_some());
        for tache in cle_famille.enum_keys().filter_map(Result::ok) {
            let Ok(cle_tache) = cle_famille.open_subkey(&tache) else {
                continue;
            };
            let Some(etat) = mot(&cle_tache, "State").filter(|e| tache_reglable(*e)) else {
                continue;
            };
            let activee = mot(&cle_tache, "UserEnabledStartupOnce").is_some_and(|v| v != 0);
            // Listée seulement si le manifeste d'un paquet installé déclare bien cette tâche.
            let declaree = paquets
                .get(&famille.to_ascii_lowercase())
                .into_iter()
                .flatten()
                .find_map(|(complet, dossier)| {
                    Some((complet, dossier, tache_declaree(&manifeste(dossier)?, &tache)?))
                });
            let Some((complet, dossier, info)) = declaree else {
                continue;
            };
            let affiche = ressource(complet, &info.paquet, &info.nom)
                .or_else(|| ressource(complet, &info.paquet, &info.nom_du_paquet))
                .unwrap_or_else(|| info.paquet.clone());
            let commande = info
                .executable
                .as_deref()
                .filter(|e| !e.contains("..") && !e.contains(':') && !e.starts_with('\\'))
                .map(|e| format!(r"{dossier}\{e}"))
                .unwrap_or_default();
            programmes.push(Programme {
                source: Source::Store,
                nom: format!("{famille}!{tache}"),
                commande,
                affiche,
                actif: tache_demarre(etat, ouverte, activee),
                editeur: ressource(complet, &info.paquet, &info.editeur),
            });
        }
    }
    programmes
}

/// Tout ce qui est configuré pour se lancer à l'ouverture de session. Une source illisible n'empêche pas les autres.
pub(crate) fn lister() -> Vec<Programme> {
    let mut tous = cles_run(Source::Utilisateur);
    tous.extend(cles_run(Source::Machine));
    tous.extend(cles_run(Source::Machine32));
    tous.extend(dossier(Source::DossierUtilisateur));
    tous.extend(dossier(Source::DossierCommun));
    tous.extend(store());
    tous
}
