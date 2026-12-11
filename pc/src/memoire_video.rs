//! Les programmes qui gardent beaucoup de mémoire vidéo dédiée (un modèle de langage chargé, un jeu resté ouvert),
//! d'après le compteur Windows « GPU Process Memory ». Lecture seule.

use std::collections::BTreeMap;
use std::fmt;

/// En dessous, un programme ne gêne pas (navigateur, Steam, fond d'écran animé).
pub const SEUIL: u64 = 1 << 30;

/// Le système (composition des fenêtres) ne compte pas.
const IGNORES: [&str; 2] = ["dwm", "csrss"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occupant {
    pub nom: String,
    pub octets: u64,
}

/// « llama-server (10,5 Go) ».
impl fmt::Display for Occupant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dixiemes = (self.octets.saturating_mul(10) + (1 << 29)) >> 30;
        write!(f, "{} ({},{} Go)", self.nom, dixiemes / 10, dixiemes % 10)
    }
}

/// Le numéro du processus dans « pid_12004_luid_0x00000000_0x00009ece_phys_0 ».
fn processus(instance: &str) -> Option<u32> {
    instance.strip_prefix("pid_")?.split('_').next()?.parse().ok()
}

/// Les gros occupants, le plus gros d'abord : les mesures du compteur regroupées par processus, `moi` écarté.
#[must_use]
pub fn gros(mesures: &[(String, u64)], nom_de: impl Fn(u32) -> Option<String>, moi: &[u32]) -> Vec<Occupant> {
    let mut totaux: BTreeMap<u32, u64> = BTreeMap::new();
    for (instance, octets) in mesures {
        if let Some(pid) = processus(instance) {
            let total = totaux.entry(pid).or_default();
            *total = total.saturating_add(*octets);
        }
    }
    let mut occupants: Vec<Occupant> = totaux
        .into_iter()
        .filter(|(pid, octets)| *octets >= SEUIL && !moi.contains(pid))
        .filter_map(|(pid, octets)| {
            let nom = nom_de(pid)?;
            (!IGNORES.iter().any(|i| i.eq_ignore_ascii_case(&nom))).then_some(Occupant { nom, octets })
        })
        .collect();
    occupants.sort_by_key(|o| std::cmp::Reverse(o.octets));
    occupants
}

/// Les gros occupants du moment, hors cet exe ; vide si le compteur est illisible.
#[cfg(windows)]
#[must_use]
pub fn lire() -> Vec<Occupant> {
    gros(
        &windows_pdh::mesures(),
        windows_pdh::nom_du_processus,
        &[std::process::id()],
    )
}

#[cfg(windows)]
mod windows_pdh {
    // Tout ce module appelle Windows : l'exception `unsafe` vaut pour lui entier, chaque bloc dit ce qui le rend sûr.
    #![allow(unsafe_code)]

    use std::path::Path;

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::core::{PCWSTR, PWSTR, w};

    /// Au-delà, le compteur dit n'importe quoi.
    const OCTETS_MAX: u32 = 4 * 1024 * 1024;

    /// Une requête de compteurs, refermée avec elle.
    struct Requete(PDH_HQUERY);

    impl Drop for Requete {
        fn drop(&mut self) {
            // SAFETY : requête ouverte, refermée une seule fois.
            let _ = unsafe { PdhCloseQuery(self.0) };
        }
    }

    pub(super) fn mesures() -> Vec<(String, u64)> {
        let mut ouverte = PDH_HQUERY::default();
        // SAFETY : sortie locale, aucune source (compteurs en direct).
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut ouverte) } != 0 {
            return Vec::new();
        }
        let requete = Requete(ouverte);
        let mut compteur = PDH_HCOUNTER::default();
        let chemin = w!("\\GPU Process Memory(*)\\Dedicated Usage");
        // SAFETY : requête ouverte, chemin constant, sortie locale.
        if unsafe { PdhAddEnglishCounterW(requete.0, chemin, 0, &raw mut compteur) } != 0 {
            return Vec::new();
        }
        // SAFETY : requête ouverte.
        if unsafe { PdhCollectQueryData(requete.0) } != 0 {
            return Vec::new();
        }
        let (mut taille, mut nombre) = (0_u32, 0_u32);
        // SAFETY : premier appel sans tampon, qui donne la taille voulue.
        let etat = unsafe {
            PdhGetFormattedCounterArrayW(compteur, PDH_FMT_LARGE, &raw mut taille, &raw mut nombre, None)
        };
        if etat != PDH_MORE_DATA || taille > OCTETS_MAX {
            return Vec::new();
        }
        // En mots de 8 octets : le tampon commence par des structures, suivies de leurs noms.
        let mut tampon = vec![0_u64; (taille as usize).div_ceil(8)];
        let debut = tampon.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY : tampon aligné et d'au moins `taille` octets.
        let etat = unsafe {
            PdhGetFormattedCounterArrayW(
                compteur,
                PDH_FMT_LARGE,
                &raw mut taille,
                &raw mut nombre,
                Some(debut),
            )
        };
        if etat != 0 {
            return Vec::new();
        }
        // SAFETY : Windows a rempli `nombre` éléments au début du tampon, qui vit jusqu'à la fin de la fonction.
        let elements = unsafe { std::slice::from_raw_parts(debut, nombre as usize) };
        elements
            .iter()
            .filter(|e| e.FmtValue.CStatus <= 1)
            .filter_map(|e| {
                // SAFETY : nom terminé par un zéro, placé dans le tampon par Windows.
                let nom = unsafe { e.szName.to_string() }.ok()?;
                // SAFETY : le format demandé est l'entier 64 bits.
                let octets = unsafe { e.FmtValue.Anonymous.largeValue };
                Some((nom, u64::try_from(octets).unwrap_or(0)))
            })
            .collect()
    }

    /// Le nom de l'exe sans « .exe » ; `None` si le processus a disparu ou se protège.
    pub(super) fn nom_du_processus(pid: u32) -> Option<String> {
        // SAFETY : droit de lecture minimal, poignée refermée plus bas.
        let processus = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut tampon = [0_u16; 1024];
        let mut longueur = 1024_u32;
        // SAFETY : tampon local de `longueur` caractères.
        let lu = unsafe {
            QueryFullProcessImageNameW(
                processus,
                PROCESS_NAME_WIN32,
                PWSTR(tampon.as_mut_ptr()),
                &raw mut longueur,
            )
        };
        // SAFETY : poignée ouverte ci-dessus, refermée une seule fois.
        let _ = unsafe { CloseHandle(processus) };
        lu.ok()?;
        let chemin = String::from_utf16_lossy(tampon.get(..longueur as usize)?);
        Path::new(&chemin)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_instances_se_regroupent_par_processus_et_seuls_les_gros_restent() {
        let mesure = |pid: u32, octets: u64| (format!("pid_{pid}_luid_0x0_0x9ece_phys_0"), octets);
        let mesures = [
            mesure(10, 6 * SEUIL),
            mesure(10, 5 * SEUIL),
            mesure(20, SEUIL / 2),
            mesure(30, 2 * SEUIL),
            mesure(40, 3 * SEUIL),
            ("autre".to_owned(), 9 * SEUIL),
        ];
        let nom = |pid| match pid {
            10 => Some("llama-server".to_owned()),
            30 => Some("dwm".to_owned()),
            40 => Some("moi".to_owned()),
            _ => None,
        };
        let occupants = gros(&mesures, nom, &[40]);
        assert_eq!(occupants.len(), 1);
        assert_eq!(occupants[0].to_string(), "llama-server (11,0 Go)");
    }

    /// Sur ce PC : le compteur se lit sans erreur.
    #[cfg(windows)]
    #[test]
    #[ignore = "lit les compteurs de ce PC"]
    fn le_compteur_de_ce_pc_se_lit() {
        println!("{:?}", lire());
        assert!(!windows_pdh::mesures().is_empty());
    }
}
