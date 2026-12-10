//! La mémoire encore libre sur la carte, tous programmes confondus, d'après le compteur Windows « GPU Adapter
//! Memory » : le budget de Direct3D ne voit que ce processus. Sans elle, un test mémoire lancé à côté d'un LLM chargé
//! déborderait en mémoire système et ne mesurerait plus que le PCIe.

use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::{PCWSTR, w};

/// Début du nom d'instance d'une carte dans les compteurs, d'après son identifiant local.
fn prefixe(luid: [u8; 8]) -> String {
    let [a, b, c, d, e, f, g, h] = luid;
    let bas = u32::from_le_bytes([a, b, c, d]);
    let haut = u32::from_le_bytes([e, f, g, h]);
    format!("luid_0x{haut:08x}_0x{bas:08x}")
}

/// Une requête de compteurs, fermée avec elle.
struct Requete(PDH_HQUERY);

impl Drop for Requete {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY : requête ouverte par nous, fermée une fois.
        unsafe { PdhCloseQuery(self.0) };
    }
}

/// Octets de mémoire dédiée pris sur la carte par tous les programmes ; `None` si le compteur est illisible.
#[allow(unsafe_code)]
fn octets_pris(luid: [u8; 8]) -> Option<u64> {
    let mut requete = PDH_HQUERY::default();
    // SAFETY : pointeur vers une poignée locale.
    if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut requete) } != 0 {
        return None;
    }
    let requete = Requete(requete);
    let mut compteur = PDH_HCOUNTER::default();
    // SAFETY : requête ouverte, chemin constant, pointeur vers une poignée locale.
    let ajoute = unsafe {
        PdhAddEnglishCounterW(
            requete.0,
            w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
            0,
            &mut compteur,
        )
    };
    // SAFETY : requête ouverte.
    if ajoute != 0 || unsafe { PdhCollectQueryData(requete.0) } != 0 {
        return None;
    }
    let (mut taille, mut nombre) = (0_u32, 0_u32);
    // SAFETY : sans tampon, PDH ne fait qu'écrire la taille nécessaire.
    let lu = unsafe { PdhGetFormattedCounterArrayW(compteur, PDH_FMT_LARGE, &mut taille, &mut nombre, None) };
    if lu != PDH_MORE_DATA {
        return None;
    }
    // Des mots de 8 octets : le tampon est aligné pour les structures que PDH y range, noms compris.
    let mut tampon = vec![0_u64; (taille as usize).div_ceil(8)];
    let elements = tampon.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    // SAFETY : tampon d'au moins `taille` octets.
    let lu = unsafe {
        PdhGetFormattedCounterArrayW(compteur, PDH_FMT_LARGE, &mut taille, &mut nombre, Some(elements))
    };
    if lu != 0 {
        return None;
    }
    // SAFETY : PDH a écrit `nombre` éléments au début du tampon, qui vit jusqu'à la fin de la fonction.
    let elements = unsafe { std::slice::from_raw_parts(elements, nombre as usize) };
    let voulu = prefixe(luid);
    let mut trouves = elements
        .iter()
        .filter(|e| {
            // SAFETY : nom terminé par un zéro, rangé par PDH dans le tampon.
            unsafe { e.szName.to_string() }.is_ok_and(|n| n.to_ascii_lowercase().starts_with(&voulu))
        })
        .map(|e| {
            // SAFETY : le format demandé est l'entier long.
            let valeur = unsafe { e.FmtValue.Anonymous.largeValue };
            u64::try_from(valeur).unwrap_or(0)
        })
        .peekable();
    trouves.peek()?;
    Some(trouves.sum())
}

/// Octets de mémoire dédiée encore libres sur la carte ; `None` si Windows ne le dit pas.
pub(crate) fn libre(luid: [u8; 8], dediee: u64) -> Option<u64> {
    octets_pris(luid).map(|pris| dediee.saturating_sub(pris))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_nom_d_instance_suit_l_identifiant_de_la_carte() {
        let mut luid = [0_u8; 8];
        luid[..4].copy_from_slice(&0x0000_D1E8_u32.to_le_bytes());
        luid[4..].copy_from_slice(&1_i32.to_le_bytes());
        assert_eq!(prefixe(luid), "luid_0x00000001_0x0000d1e8");
    }
}
