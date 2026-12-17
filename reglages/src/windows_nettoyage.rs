//! Le vrai Windows du nettoyage : les emplacements, demandés à Windows et non à l'environnement (que tout programme de
//! l'utilisateur peut changer, et l'appli tourne en administrateur), et les outils officiels que le nettoyage appelle :
//! DISM, Nettoyage de disque, la commande de l'optimisation de la distribution.

// Un seul appel de l'API de Windows (l'espace libre) : l'exception `unsafe` vaut pour lui, et dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use aria_pc::inventaire::{
    donnees_communes, donnees_locales, dossier_windows, profil_utilisateur, programmes, system32,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::PCWSTR;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_SET_VALUE, KEY_WRITE};

use crate::nettoyage::{Chemins, ElementDeDisque, Outils, pourcentage_de_dism};
use crate::windows_reel::lancer_en_continu;

const VOLUME_CACHES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches";
/// Le numéro de profil de Nettoyage de disque que le nettoyage se réserve.
const PROFIL: u32 = 6060;
const REGLAGE: &str = "StateFlags6060";
/// « La fin du nettoyage officiel » : DISM rend 3010 quand un redémarrage termine le travail.
const DISM_REDEMARRAGE: i32 = 3010;

/// Les emplacements de ce PC. `None` si Windows ne dit pas où est son propre dossier.
#[must_use]
pub fn chemins_de_ce_pc() -> Option<Chemins> {
    let windows = dossier_windows()?;
    let local = donnees_locales()?;
    let profil = profil_utilisateur()?;
    let local_low = local.parent()?.join("LocalLow");
    let roaming = local.parent()?.join("Roaming");
    let lecteur = PathBuf::from(windows.ancestors().last()?);
    let programmes = programmes();
    let vitaux: Vec<PathBuf> = [
        Some(windows.clone()),
        Some(profil),
        programmes.clone(),
        programmes
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.join("Program Files (x86)")),
        donnees_communes(),
        Some(local.clone()),
        Some(roaming),
        system32(),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some(Chemins {
        // Le dossier temporaire de la personne est celui de son profil, pas celui que dit une variable d'environnement.
        temporaires: vec![local.join("Temp"), windows.join("Temp")],
        caches_de_shaders: vec![
            local.join(r"NVIDIA\DXCache"),
            local.join(r"NVIDIA\GLCache"),
            local.join(r"NVIDIA Corporation\NV_Cache"),
            local.join("D3DSCache"),
            local.join(r"AMD\DxCache"),
            local.join(r"AMD\DxcCache"),
            local.join(r"AMD\VkCache"),
            local_low.join(r"Intel\ShaderCache"),
        ],
        // LiveKernelReports : ce que Windows écrit quand un pilote se bloque sans écran bleu (le pilote graphique, surtout).
        dossiers_de_plantage: vec![
            windows.join("Minidump"),
            local.join("CrashDumps"),
            windows.join("LiveKernelReports"),
        ],
        fichiers_de_plantage: vec![windows.join("MEMORY.DMP")],
        distribution: windows.join(
            r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache",
        ),
        ancien_windows: lecteur.join("Windows.old"),
        lecteur_systeme: lecteur,
        miniatures: local.join(r"Microsoft\Windows\Explorer"),
        vitaux,
    })
}

pub struct VraisOutils;

/// La dernière ligne qui dit quelque chose.
fn derniere_ligne(lignes: &[String]) -> String {
    lignes
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())
        .cloned()
        .unwrap_or_default()
}

/// Le PowerShell de Windows, sous `System32`.
const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

/// Le script que PowerShell exécute : `derniere`, après avoir limité la recherche des modules à ceux de Windows. Il
/// tourne avec les droits, et Windows PowerShell cherche sinon d'abord dans les documents de la personne.
fn commande_de_distribution(derniere: &str) -> String {
    let debut = "$ErrorActionPreference = 'Stop'; $PSModuleAutoLoadingPreference = 'None'; \
                 $env:PSModulePath = $PSHOME + '\\Modules'; \
                 $module = $PSHOME + '\\Modules\\DeliveryOptimization'; \
                 if ([IO.Directory]::Exists($module)) { Import-Module $module -DisableNameChecking }";
    format!("{debut}; {derniere}")
}

impl Outils for VraisOutils {
    fn vider_la_distribution(&self) -> Result<(), String> {
        let mut lignes = Vec::new();
        let script =
            commande_de_distribution(r"DeliveryOptimization\Delete-DeliveryOptimizationCache -Force");
        let code = lancer_en_continu(
            POWERSHELL,
            &["-NoProfile", "-NonInteractive", "-Command", &script],
            Duration::from_secs(600),
            &mut |l| lignes.push(l.to_owned()),
        )?;
        if code == 0 {
            Ok(())
        } else {
            Err(
                format!("Commande refusée (code {code}) {}", derniere_ligne(&lignes))
                    .trim()
                    .to_owned(),
            )
        }
    }

    fn nettoyer_les_composants(&self, progression: &mut dyn FnMut(f64)) -> Result<(), String> {
        let mut lignes = Vec::new();
        let code = lancer_en_continu(
            "dism.exe",
            &["/Online", "/Cleanup-Image", "/StartComponentCleanup", "/English"],
            Duration::from_secs(2 * 3600),
            &mut |l| {
                if let Some(pourcent) = pourcentage_de_dism(l) {
                    progression(pourcent);
                }
                lignes.push(l.to_owned());
            },
        )?;
        if code == 0 || code == DISM_REDEMARRAGE {
            Ok(())
        } else {
            Err(format!("DISM a échoué (code {code}) {}", derniere_ligne(&lignes))
                .trim()
                .to_owned())
        }
    }

    fn nettoyage_de_disque(&self, element: ElementDeDisque) -> Result<(), String> {
        let (gestionnaire, titre) = match element {
            ElementDeDisque::AncienWindows => {
                ("Previous Installations", "Installations précédentes de Windows")
            }
            ElementDeDisque::Miniatures => ("Thumbnail Cache", "Miniatures"),
        };
        let racine = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(VOLUME_CACHES, KEY_WRITE | winreg::enums::KEY_READ)
            .map_err(|_| "Réglages de Nettoyage de disque introuvables.".to_owned())?;
        // Un profil propre : seul cet élément est coché.
        for nom in racine.enum_keys().flatten() {
            if let Ok(autre) = racine.open_subkey_with_flags(&nom, KEY_SET_VALUE) {
                let _ = autre.delete_value(REGLAGE);
            }
        }
        let choisi = racine
            .open_subkey_with_flags(gestionnaire, KEY_SET_VALUE)
            .map_err(|_| format!("Élément « {titre} » introuvable dans Nettoyage de disque."))?;
        choisi
            .set_value(REGLAGE, &2_u32)
            .map_err(|e| format!("Profil de Nettoyage de disque non écrit : {e}"))?;
        let profil = format!("/sagerun:{PROFIL}");
        let issue = lancer_en_continu(
            "cleanmgr.exe",
            &[&profil],
            Duration::from_secs(2 * 3600),
            &mut |_| {},
        );
        // La coche se retire, quoi qu'il arrive.
        let _ = choisi.delete_value(REGLAGE);
        issue.map(|_| ())
    }

    fn espace_libre(&self, lecteur: &Path) -> u64 {
        let texte: Vec<u16> = lecteur.to_string_lossy().encode_utf16().chain([0]).collect();
        let mut libre = 0_u64;
        // SAFETY : chemin terminé par un zéro ; un seul pointeur de sortie, vers un entier local.
        let lu = unsafe { GetDiskFreeSpaceExW(PCWSTR(texte.as_ptr()), Some(&raw mut libre), None, None) };
        if lu.is_ok() { libre } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::nettoyage::{analyser, racine_sure_pour_les_essais};

    /// Lit les vrais dossiers de ce PC, sans rien supprimer : `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore = "lit les vrais dossiers du PC"]
    fn l_analyse_du_vrai_pc_se_fait() {
        let chemins = chemins_de_ce_pc().expect("Windows donne ses dossiers");
        for racine in chemins
            .temporaires
            .iter()
            .chain(&chemins.caches_de_shaders)
            .chain(&chemins.dossiers_de_plantage)
        {
            assert!(
                racine_sure_pour_les_essais(racine, &chemins.vitaux),
                "{} n'est pas une racine sûre",
                racine.display()
            );
        }
        let elements = analyser(&chemins, SystemTime::now());
        for e in &elements {
            println!("{:?} : {:?} octets, {} fichiers", e.genre, e.octets, e.fichiers);
        }
        println!(
            "espace libre : {} o",
            VraisOutils.espace_libre(&chemins.lecteur_systeme)
        );
        assert!(elements.len() >= 7);
    }

    #[test]
    fn la_distribution_ne_charge_que_les_modules_de_windows() {
        let modules = aria_pc::inventaire::system32()
            .expect("Windows donne son dossier")
            .join(r"WindowsPowerShell\v1.0\Modules");
        let distribution = modules.join("DeliveryOptimization");
        // Sans le module (Windows Server réduit), seul l'ordre de recherche se vérifie.
        let present = distribution.is_dir();
        let script = commande_de_distribution(if present {
            r"$env:PSModulePath; (Get-Command DeliveryOptimization\Delete-DeliveryOptimizationCache).Module.ModuleBase"
        } else {
            "$env:PSModulePath"
        });
        let mut lignes = Vec::new();
        let code = lancer_en_continu(
            POWERSHELL,
            &["-NoProfile", "-NonInteractive", "-Command", &script],
            Duration::from_secs(120),
            &mut |l| lignes.push(l.trim().to_owned()),
        )
        .expect("PowerShell se lance");
        lignes.retain(|l| !l.is_empty());
        assert_eq!(code, 0, "{lignes:?}");
        let attendues: Vec<PathBuf> = if present {
            vec![modules, distribution]
        } else {
            vec![modules]
        };
        assert_eq!(lignes.len(), attendues.len(), "{lignes:?}");
        for (ligne, attendue) in lignes.iter().zip(attendues) {
            assert!(
                ligne.eq_ignore_ascii_case(&attendue.to_string_lossy()),
                "{ligne} au lieu de {}",
                attendue.display()
            );
        }
    }

    #[test]
    fn la_racine_de_chaque_nettoyage_est_sure_et_aucun_chemin_ne_vient_de_l_environnement() {
        let chemins = chemins_de_ce_pc().expect("Windows donne ses dossiers");
        let toutes: Vec<&PathBuf> = chemins
            .temporaires
            .iter()
            .chain(&chemins.caches_de_shaders)
            .chain(&chemins.dossiers_de_plantage)
            .collect();
        assert!(toutes.len() >= 12);
        for racine in toutes {
            assert!(
                racine_sure_pour_les_essais(racine, &chemins.vitaux),
                "{}",
                racine.display()
            );
        }
        assert!(chemins.vitaux.len() >= 6);
    }
}
