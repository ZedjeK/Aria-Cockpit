//! Les disques du PC et leur remplissage. Lecture seule ; un lecteur sans média, ou un partage éteint, est ignoré.

use serde::Serialize;

/// Ce qu'est un disque pour Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GenreDeDisque {
    Fixe,
    Amovible,
}

/// Un disque du PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disque {
    /// Sa racine : `C:\`.
    pub chemin: String,
    /// Son nom, tel que l'Explorateur le montre ; vide s'il n'en a pas.
    pub nom: String,
    pub genre: GenreDeDisque,
    pub total: u64,
    pub libre: u64,
}

/// Les racines d'une liste de Windows : des textes séparés par des zéros.
fn racines(liste: &[u16]) -> Vec<Vec<u16>> {
    liste
        .split(|c| *c == 0)
        .filter(|r| !r.is_empty())
        .map(<[u16]>::to_vec)
        .collect()
}

/// Les disques internes et externes du PC, dans l'ordre des lettres ; ni lecteur réseau, ni lecteur optique.
#[cfg(windows)]
#[must_use]
pub fn lister() -> Vec<Disque> {
    use windows::Win32::Storage::FileSystem::GetLogicalDriveStringsW;

    // Vingt-six lettres, quatre caractères chacune, et le zéro final.
    let mut liste = [0_u16; 26 * 4 + 1];
    // SAFETY : le tableau est à nous et sa taille est donnée avec lui.
    #[allow(unsafe_code)]
    let longueur = unsafe { GetLogicalDriveStringsW(Some(&mut liste)) };
    let longueur = usize::try_from(longueur).unwrap_or(0);
    racines(liste.get(..longueur).unwrap_or_default())
        .iter()
        .filter_map(|r| decrire(r))
        .collect()
}

#[cfg(windows)]
fn decrire(racine: &[u16]) -> Option<Disque> {
    use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW};
    use windows::core::PCWSTR;

    // Valeurs de `GetDriveTypeW` (winbase.h).
    const AMOVIBLE: u32 = 2;
    const FIXE: u32 = 3;

    let mut zero = racine.to_vec();
    zero.push(0);
    let chemin = PCWSTR(zero.as_ptr());
    // SAFETY : `zero` finit par un zéro et vit jusqu'à la fin de la fonction.
    #[allow(unsafe_code)]
    let genre = match unsafe { GetDriveTypeW(chemin) } {
        FIXE => GenreDeDisque::Fixe,
        AMOVIBLE => GenreDeDisque::Amovible,
        _ => return None,
    };
    let (mut total, mut libre) = (0_u64, 0_u64);
    // SAFETY : même chemin ; les deux nombres sont à nous.
    #[allow(unsafe_code)]
    unsafe { GetDiskFreeSpaceExW(chemin, None, Some(&raw mut total), Some(&raw mut libre)) }.ok()?;
    let mut nom = [0_u16; 261];
    // SAFETY : même chemin ; le tableau du nom est à nous et sa taille est donnée avec lui.
    #[allow(unsafe_code)]
    let nomme = unsafe { GetVolumeInformationW(chemin, Some(&mut nom), None, None, None, None) }.is_ok();
    let fin = nom.iter().position(|c| *c == 0).unwrap_or(nom.len());
    Some(Disque {
        chemin: String::from_utf16_lossy(racine),
        nom: if nomme {
            String::from_utf16_lossy(nom.get(..fin).unwrap_or_default())
        } else {
            String::new()
        },
        genre,
        total,
        libre,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_liste_de_windows_se_coupe_aux_zeros() {
        let liste: Vec<u16> = "C:\\\0D:\\\0\0".encode_utf16().collect();
        let lues: Vec<String> = racines(&liste)
            .iter()
            .map(|r| String::from_utf16_lossy(r))
            .collect();
        assert_eq!(lues, [r"C:\", r"D:\"]);
        assert!(racines(&[]).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn le_disque_du_systeme_est_la_et_ses_tailles_se_tiennent() {
        let disques = lister();
        let systeme = std::env::var("SystemDrive").unwrap().to_uppercase();
        assert!(
            disques
                .iter()
                .any(|d| d.chemin.to_uppercase().starts_with(&systeme))
        );
        for d in disques {
            assert!(d.total > 0 && d.libre <= d.total, "{d:?}");
        }
    }
}
