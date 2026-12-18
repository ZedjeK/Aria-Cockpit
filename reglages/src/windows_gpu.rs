//! La vraie carte NVIDIA (écritures NVML) et la tâche planifiée qui repose son réglage à l'ouverture de session. La
//! tâche tourne en administrateur : elle n'est créée que pour un exe installé dans `Program Files`.

// Tout ce module appelle NVML et Windows : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le
// rend sûr.
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::path::PathBuf;

use aria_pc::carte_gpu::{Appareil, Carte, Decalage, HORLOGE_COEUR};
use aria_pc::reglage_gpu::{Identite, Limites};
use time::OffsetDateTime;
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::gpu::Gpu;
use crate::systeme::Issue;
use crate::windows_reel::{executer, sortie_de};

const TACHE: &str = r"Aria Cockpit\Profil GPU";
const ANCIENNE_TACHE: &str = r"Aria\Profil GPU";
/// L'argument par lequel la tâche lance l'exe.
pub const ARGUMENT: &str = "--gpu-profile";

pub struct CarteReelle(Carte);

impl CarteReelle {
    /// La première carte NVIDIA, si NVML la donne.
    #[must_use]
    pub fn ouvrir() -> Option<Self> {
        Carte::ouvrir().map(Self)
    }

    fn controler(statut: i32, quoi: &str) -> Issue {
        match statut {
            0 => Ok(()),
            2 => Err(format!("{quoi} : valeur refusée par le pilote.")),
            3 => Err(format!(
                "{quoi} : non pris en charge par ce pilote ou cette carte."
            )),
            4 => Err(format!("{quoi} : il faut les droits administrateur.")),
            autre => Err(format!("{quoi} : erreur NVML {autre}.")),
        }
    }

    fn absente(quoi: &str) -> String {
        format!("{quoi} : fonction absente de ce pilote.")
    }
}

/// L'exe installé, seul digne d'une tâche administrateur ou d'un processus lancé avec ses droits.
///
/// # Errors
/// L'exe n'est pas dans `Program Files`, que seuls les administrateurs modifient.
pub fn exe_installe() -> Issue<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let programmes = aria_pc::inventaire::programmes().ok_or("Le dossier Program Files est introuvable.")?;
    if exe.starts_with(&programmes) {
        Ok(exe)
    } else {
        Err("« Garder au démarrage » demande l'appli installée dans Program Files.".to_owned())
    }
}

/// La commande que lance la tâche, si elle existe.
#[must_use]
pub fn commande_de_la_tache() -> Option<String> {
    let xml = sortie_de("schtasks.exe", &["/Query", "/TN", TACHE, "/XML"]).ok()?;
    let (_, reste) = xml.split_once("<Command>")?;
    let (commande, _) = reste.split_once("</Command>")?;
    Some(commande.trim().trim_matches('"').replace("&quot;", ""))
}

fn existe(tache: &str) -> bool {
    executer("schtasks.exe", &["/Query", "/TN", tache]).is_ok()
}

/// La tâche « Profil GPU » de l'appli est-elle là ? Se lit sans les droits.
#[must_use]
pub fn tache_presente() -> bool {
    existe(TACHE)
}

/// Retire la tâche « Profil GPU » et l'ancienne de la 0.30. Demande les droits administrateur, mais pas de carte
/// NVIDIA : la tâche reste après un changement de carte, et se retire quand même.
///
/// # Errors
/// Le planificateur refuse.
pub fn retirer_les_taches() -> Issue {
    for tache in [TACHE, ANCIENNE_TACHE] {
        if existe(tache) {
            executer("schtasks.exe", &["/Delete", "/TN", tache, "/F"])?;
        }
    }
    Ok(())
}

impl Gpu for CarteReelle {
    fn identite(&self) -> Identite {
        self.0.identite()
    }

    fn limites(&self) -> Option<Limites> {
        self.0.limites()
    }

    fn puissance(&self) -> Option<u32> {
        self.0.puissance()
    }

    fn decalage(&self, horloge: u32) -> Option<i32> {
        self.0.decalage(horloge).map(|(valeur, _, _)| valeur)
    }

    fn retirer_plafond(&self) -> Issue {
        let quoi = "Retrait du plafond de fréquence";
        // SAFETY : nvmlDeviceResetGpuLockedClocks(appareil).
        let retirer: unsafe extern "C" fn(Appareil) -> i32 =
            unsafe { self.0.nvml.fonction(c"nvmlDeviceResetGpuLockedClocks") }
                .ok_or_else(|| Self::absente(quoi))?;
        // SAFETY : appareil valide.
        Self::controler(unsafe { retirer(self.0.appareil) }, quoi)
    }

    fn poser_plafond(&self, min: u32, max: u32) -> Issue {
        let quoi = "Plafond de fréquence";
        // SAFETY : nvmlDeviceSetGpuLockedClocks(appareil, min, max).
        let poser: unsafe extern "C" fn(Appareil, u32, u32) -> i32 =
            unsafe { self.0.nvml.fonction(c"nvmlDeviceSetGpuLockedClocks") }
                .ok_or_else(|| Self::absente(quoi))?;
        // SAFETY : appareil valide.
        Self::controler(unsafe { poser(self.0.appareil, min, max) }, quoi)
    }

    fn poser_puissance(&self, milliwatts: u32) -> Issue {
        let quoi = "Limite de puissance";
        // SAFETY : nvmlDeviceSetPowerManagementLimit(appareil, milliwatts).
        let poser: unsafe extern "C" fn(Appareil, u32) -> i32 =
            unsafe { self.0.nvml.fonction(c"nvmlDeviceSetPowerManagementLimit") }
                .ok_or_else(|| Self::absente(quoi))?;
        // SAFETY : appareil valide.
        Self::controler(unsafe { poser(self.0.appareil, milliwatts) }, quoi)
    }

    fn poser_decalage(&self, horloge: u32, mhz: i32) -> Issue {
        let quoi = if horloge == HORLOGE_COEUR {
            "Décalage GPU"
        } else {
            "Décalage mémoire"
        };
        // SAFETY : nvmlDeviceSetClockOffsets(appareil, *mut nvmlClockOffset_t).
        let poser: Option<unsafe extern "C" fn(Appareil, *mut Decalage) -> i32> =
            unsafe { self.0.nvml.fonction(c"nvmlDeviceSetClockOffsets") };
        if let Some(poser) = poser {
            let mut demande = Decalage::demande(horloge, mhz);
            // SAFETY : structure versionnée de 24 octets.
            return Self::controler(unsafe { poser(self.0.appareil, &raw mut demande) }, quoi);
        }
        let ancienne: &CStr = if horloge == HORLOGE_COEUR {
            c"nvmlDeviceSetGpcClkVfOffset"
        } else {
            c"nvmlDeviceSetMemClkVfOffset"
        };
        // SAFETY : signature (appareil, i32).
        let poser: unsafe extern "C" fn(Appareil, i32) -> i32 =
            unsafe { self.0.nvml.fonction(ancienne) }.ok_or_else(|| Self::absente(quoi))?;
        // SAFETY : appareil valide.
        Self::controler(unsafe { poser(self.0.appareil, mhz) }, quoi)
    }

    fn tache_existe(&self) -> bool {
        existe(TACHE)
    }

    fn tache_possible(&self) -> Issue {
        exe_installe().map(|_| ())
    }

    fn creer_la_tache(&self) -> Issue {
        let exe = exe_installe()?;
        let commande = format!("\"{}\" {ARGUMENT}", exe.display());
        // 20 secondes après l'ouverture de session : le pilote est prêt.
        executer(
            "schtasks.exe",
            &[
                "/Create", "/TN", TACHE, "/TR", &commande, "/SC", "ONLOGON", "/RL", "HIGHEST", "/DELAY",
                "0000:20", "/F",
            ],
        )?;
        if existe(ANCIENNE_TACHE) {
            executer("schtasks.exe", &["/Delete", "/TN", ANCIENNE_TACHE, "/F"])?;
        }
        Ok(())
    }

    fn supprimer_la_tache(&self) -> Issue {
        retirer_les_taches()
    }

    fn demarrage_de_windows(&self) -> OffsetDateTime {
        // SAFETY : appel sans argument.
        let depuis = unsafe { GetTickCount64() };
        aria_pc::diagnostic::maintenant() - time::Duration::milliseconds(i64::try_from(depuis).unwrap_or(0))
    }
}
