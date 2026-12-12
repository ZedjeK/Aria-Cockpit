//! Les cœurs Tensor, vérifiés bit à bit : multiplication-accumulation INT8 vers INT32 (instructions `wmma` du noyau),
//! exacte et sans arrondi, donc comparable au résultat calculé sur le processeur. C'est ce que fait une IA locale, et
//! que ni le rendu 3D ni les calculs par shader ne sollicitent.
//!
//! Ce module tient le calcul attendu et la comparaison ; le lancement sur la carte est dans [`crate::cuda`].

/// Paires de tuiles du réservoir, lues en boucle par chaque warp.
const PAIRES: usize = 64;
/// Côté d'une tuile.
const COTE: usize = 16;
/// Octets d'une tuile : 16 × 16 valeurs INT8.
const TUILE: usize = COTE * COTE;
/// Résultats de 32 bits écrits par chaque warp.
pub const ELEMENTS: usize = TUILE;
/// Multiplications par segment : chaque segment tombe sur chaque paire le même nombre de fois.
pub const ITERATIONS: u32 = 4096;
/// Graine du générateur : la même que le banc C#, pour des données identiques.
const GRAINE: u32 = 0x2545_F491;

/// Le réservoir : les tuiles A (en lignes), puis les tuiles B (en colonnes).
pub struct Reservoir {
    pub a: Vec<i8>,
    pub b: Vec<i8>,
}

impl Reservoir {
    /// Valeurs pseudo-aléatoires reproductibles (xorshift 32 bits, octet de poids fort).
    #[must_use]
    pub fn nouveau() -> Self {
        let mut etat = GRAINE;
        let mut tirer = || {
            etat ^= etat << 13;
            etat ^= etat >> 17;
            etat ^= etat << 5;
            let [fort, ..] = etat.to_be_bytes();
            i8::from_ne_bytes([fort])
        };
        let a = (0..PAIRES * TUILE).map(|_| tirer()).collect();
        let b = (0..PAIRES * TUILE).map(|_| tirer()).collect();
        Self { a, b }
    }

    /// Pour chaque case (ligne, colonne), la somme sur les paires du produit A × B : exacte.
    #[must_use]
    pub fn totaux(&self) -> Vec<i64> {
        let mut totaux = vec![0_i64; ELEMENTS];
        for (a, b) in self
            .a
            .as_chunks::<TUILE>()
            .0
            .iter()
            .zip(self.b.as_chunks::<TUILE>().0)
        {
            let cases = totaux.iter_mut().enumerate();
            for (case, total) in cases {
                let (ligne, colonne) = (case / COTE, case % COTE);
                let ligne_a = a.iter().skip(ligne * COTE).take(COTE);
                let colonne_b = b.iter().skip(colonne * COTE).take(COTE);
                *total += ligne_a
                    .zip(colonne_b)
                    .map(|(x, y)| i64::from(*x) * i64::from(*y))
                    .sum::<i64>();
            }
        }
        totaux
    }
}

/// Ce que chaque warp doit écrire après `segments` segments. Sur la carte, le total déborde et se replie sur 32 bits :
/// le calcul attendu fait de même.
#[must_use]
pub fn attendus(totaux: &[i64], segments: u32) -> Vec<i32> {
    let par_segment = i64::from(ITERATIONS) / i64::try_from(PAIRES).unwrap_or(1);
    let passages = i64::from(segments) * par_segment;
    totaux
        .iter()
        .map(|total| {
            let [o0, o1, o2, o3, ..] = passages.wrapping_mul(*total).to_le_bytes();
            i32::from_le_bytes([o0, o1, o2, o3])
        })
        .collect()
}

/// Un résultat faux : sa position, l'attendu et l'obtenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ecart {
    pub position: usize,
    pub attendu: i32,
    pub obtenu: i32,
}

/// Ce que la comparaison a trouvé.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Comparaison {
    pub elements_faux: u64,
    /// Les warps qui ont au moins un résultat faux.
    pub warps_fautifs: Vec<usize>,
    /// Les 16 premiers écarts.
    pub premiers: Vec<Ecart>,
}

/// Compare ce que la carte a écrit (un bloc de [`ELEMENTS`] résultats par warp) à ce qu'elle devait écrire.
#[must_use]
pub fn comparer(obtenus: &[i32], attendus: &[i32]) -> Comparaison {
    let mut bilan = Comparaison::default();
    for (warp, bloc) in obtenus.chunks(ELEMENTS).enumerate() {
        let mut fautif = false;
        for (rang, (obtenu, attendu)) in bloc.iter().zip(attendus).enumerate() {
            if obtenu == attendu {
                continue;
            }
            fautif = true;
            bilan.elements_faux += 1;
            if bilan.premiers.len() < 16 {
                bilan.premiers.push(Ecart {
                    position: warp * ELEMENTS + rang,
                    attendu: *attendu,
                    obtenu: *obtenu,
                });
            }
        }
        if fautif {
            bilan.warps_fautifs.push(warp);
        }
    }
    bilan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_reservoir_est_celui_du_banc_c_sharp() {
        // Premiers tirages de xorshift32 depuis la graine, calculés à part.
        let mut etat = 0x2545_F491_u32;
        let mut attendu = Vec::new();
        for _ in 0..4 {
            etat ^= etat << 13;
            etat ^= etat >> 17;
            etat ^= etat << 5;
            attendu.push(i8::from_ne_bytes([u8::try_from(etat >> 24).unwrap()]));
        }
        let reservoir = Reservoir::nouveau();
        assert_eq!(&reservoir.a[..4], attendu.as_slice());
        assert_eq!(reservoir.a.len(), 64 * 256);
        assert_eq!(reservoir.b.len(), 64 * 256);
        assert_ne!(reservoir.a, reservoir.b);
    }

    #[test]
    fn les_totaux_suivent_le_produit_ligne_par_colonne() {
        // A rangée par lignes, B par colonnes : la case (0, 1) croise la ligne 0 de A et la colonne 1 de B.
        let mut reservoir = Reservoir {
            a: vec![0; 256],
            b: vec![0; 256],
        };
        reservoir.a[0] = 3;
        reservoir.b[16] = -5;
        let totaux = reservoir.totaux();
        assert_eq!(totaux[1], -15);
        assert_eq!(totaux.iter().filter(|t| **t != 0).count(), 1);
    }

    #[test]
    fn l_attendu_se_replie_sur_32_bits() {
        let attendu = attendus(&[1, i64::from(i32::MAX)], 1);
        assert_eq!(attendu[0], 64);
        assert_eq!(attendu[1], -64);
    }

    #[test]
    fn la_comparaison_compte_les_elements_et_les_warps_faux() {
        let attendus = vec![7; ELEMENTS];
        let mut obtenus = vec![7; ELEMENTS * 3];
        assert_eq!(comparer(&obtenus, &attendus), Comparaison::default());
        obtenus[ELEMENTS + 2] = 8;
        obtenus[ELEMENTS + 3] = 9;
        let bilan = comparer(&obtenus, &attendus);
        assert_eq!(bilan.elements_faux, 2);
        assert_eq!(bilan.warps_fautifs, [1]);
        assert_eq!(bilan.premiers[0].position, ELEMENTS + 2);
    }
}
