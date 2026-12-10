//! La géométrie de la scène, sans appel à la carte : caméra, soleil, lumières, maillages et tampon de constantes.
//! Les matrices suivent la convention de `System.Numerics` (vecteurs en ligne, profondeur de 0 à 1), celle pour
//! laquelle les shaders du banc ont été écrits.

use std::f32::consts::PI;

use crate::prereglage::Prereglage;

const TAILLE_TERRAIN: f32 = 1000.0;
const HAUTEUR_TERRAIN: f32 = 90.0;
/// Octets de l'en-tête du tampon de constantes (`cbuffer Frame` des shaders).
const OCTETS_EN_TETE: usize = 288;
/// Octets du tampon : l'en-tête et 256 `float4` de lumières, arrondis à 256.
pub const OCTETS_CONSTANTES: usize = 4608;

type Vec3 = [f32; 3];
/// Une matrice en lignes.
pub type Mat4 = [[f32; 4]; 4];

fn moins(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scalaire(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vectoriel(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unitaire(a: Vec3) -> Vec3 {
    let longueur = scalaire(a, a).sqrt();
    [a[0] / longueur, a[1] / longueur, a[2] / longueur]
}

fn regarder(oeil: Vec3, cible: Vec3, haut: Vec3) -> Mat4 {
    let z = unitaire(moins(oeil, cible));
    let x = unitaire(vectoriel(haut, z));
    let y = vectoriel(z, x);
    [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [-scalaire(x, oeil), -scalaire(y, oeil), -scalaire(z, oeil), 1.0],
    ]
}

fn perspective(champ: f32, proportion: f32, pres: f32, loin: f32) -> Mat4 {
    let haut = 1.0 / (champ * 0.5).tan();
    let etendue = loin / (pres - loin);
    [
        [haut / proportion, 0.0, 0.0, 0.0],
        [0.0, haut, 0.0, 0.0],
        [0.0, 0.0, etendue, -1.0],
        [0.0, 0.0, etendue * pres, 0.0],
    ]
}

fn orthographique(largeur: f32, hauteur: f32, pres: f32, loin: f32) -> Mat4 {
    [
        [2.0 / largeur, 0.0, 0.0, 0.0],
        [0.0, 2.0 / hauteur, 0.0, 0.0],
        [0.0, 0.0, 1.0 / (pres - loin), 0.0],
        [0.0, 0.0, pres / (pres - loin), 1.0],
    ]
}

fn produit(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut c = [[0.0; 4]; 4];
    for (ligne_c, ligne_a) in c.iter_mut().zip(a) {
        for (rang, case) in ligne_c.iter_mut().enumerate() {
            *case = ligne_a
                .iter()
                .zip(b)
                .map(|(x, ligne_b)| x * ligne_b.get(rang).copied().unwrap_or(0.0))
                .sum();
        }
    }
    c
}

/// L'inverse, par élimination de Gauss avec pivot ; la matrice nulle si elle n'est pas inversible.
fn inverse(m: &Mat4) -> Mat4 {
    let mut a: [[f64; 8]; 4] = [[0.0; 8]; 4];
    for (rang, (ligne, source)) in a.iter_mut().zip(m).enumerate() {
        for (colonne, case) in ligne.iter_mut().enumerate() {
            *case = match source.get(colonne) {
                Some(&v) => f64::from(v),
                None => f64::from(u8::from(colonne == rang + 4)),
            };
        }
    }
    for colonne in 0..4 {
        let valeur = |l: &[f64; 8]| l.get(colonne).copied().unwrap_or(0.0).abs();
        let pivot = (colonne..4)
            .max_by(|&i, &j| {
                let (u, v) = (a.get(i).map_or(0.0, valeur), a.get(j).map_or(0.0, valeur));
                u.total_cmp(&v)
            })
            .unwrap_or(colonne);
        a.swap(colonne, pivot);
        let Some(ligne_pivot) = a.get(colonne).copied() else {
            return [[0.0; 4]; 4];
        };
        let diviseur = ligne_pivot.get(colonne).copied().unwrap_or(0.0);
        if diviseur.abs() < 1e-12 {
            return [[0.0; 4]; 4];
        }
        let normee = ligne_pivot.map(|v| v / diviseur);
        for (rang, ligne) in a.iter_mut().enumerate() {
            if rang == colonne {
                *ligne = normee;
                continue;
            }
            let facteur = ligne.get(colonne).copied().unwrap_or(0.0);
            for (case, v) in ligne.iter_mut().zip(normee) {
                *case -= facteur * v;
            }
        }
    }
    let mut resultat = [[0.0; 4]; 4];
    for (ligne, source) in resultat.iter_mut().zip(a) {
        for (case, v) in ligne.iter_mut().zip(source.iter().skip(4)) {
            // Retour en simple précision, celle de la carte.
            *case = *v as f32;
        }
    }
    resultat
}

/// Une lumière néon : position, rayon, couleur, intensité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lumiere {
    pub position: Vec3,
    pub rayon: f32,
    pub couleur: Vec3,
    pub intensite: f32,
}

const COULEURS: [Vec3; 4] = [
    [0.1, 0.8, 1.0],
    [1.0, 0.2, 0.7],
    [1.0, 0.55, 0.1],
    [0.6, 0.3, 1.0],
];

/// Les lumières néon, réparties en spirale au-dessus de la ville, qui tournent lentement.
#[must_use]
pub fn lumiere(rang: u32, nombre: u32, temps: f32) -> Lumiere {
    // Les rangs restent petits (au plus 128) : exacts en simple précision.
    let i = rang as f32;
    let distance = 160.0 * ((i + 0.5) / nombre as f32).sqrt();
    let angle = i * 2.399_963_2 + temps * (0.15 + 0.05 * (rang % 3) as f32);
    let hauteur = 10.0 + 8.0 * ((i * 0.618_034) % 1.0) + 3.0 * (temps * 0.7 + i).sin();
    let couleur = COULEURS.get((rang % 4) as usize).copied().unwrap_or([1.0; 3]);
    Lumiere {
        position: [angle.cos() * distance, hauteur, angle.sin() * distance],
        rayon: 38.0,
        couleur,
        intensite: 9.0,
    }
}

/// Le tampon de constantes d'une image : caméra en survol lent, soleil de fin de journée, puis les lumières.
#[must_use]
pub fn constantes(p: &Prereglage, temps: f32, proportion: f32) -> Vec<u8> {
    let angle = temps * 0.05 + 0.6;
    let rayon = 130.0_f32;
    let oeil = [angle.cos() * rayon, 55.0, angle.sin() * rayon];
    let cible = [
        (angle + 0.35).cos() * rayon * 0.35,
        8.0,
        (angle + 0.35).sin() * rayon * 0.35,
    ];
    let haut = [0.0, 1.0, 0.0];
    let vue = produit(
        &regarder(oeil, cible, haut),
        &perspective(PI / 3.0, proportion, 0.5, 2000.0),
    );
    let soleil = unitaire([0.55, 0.32, 0.42]);
    // Couvre la diagonale du terrain vue du soleil.
    let vue_soleil = produit(
        &regarder(
            [soleil[0] * 900.0, soleil[1] * 900.0, soleil[2] * 900.0],
            [0.0; 3],
            haut,
        ),
        &orthographique(1500.0, 1500.0, 1.0, 2000.0),
    );

    let mut octets = Vec::with_capacity(OCTETS_CONSTANTES);
    let mut reels = |valeurs: &[f32]| {
        for v in valeurs {
            octets.extend_from_slice(&v.to_le_bytes());
        }
    };
    for matrice in [vue, inverse(&vue), vue_soleil] {
        reels(matrice.as_flattened());
    }
    reels(&oeil);
    reels(&[temps]);
    reels(&soleil);
    reels(&[TAILLE_TERRAIN]);
    reels(&[3.0, 2.4, 1.8, HAUTEUR_TERRAIN]);
    reels(&[0.0, 0.0, 0.0, p.brume]);
    for entier in [p.lumieres, p.octaves, p.rayon_pcf, p.terrain, p.grille] {
        octets.extend_from_slice(&entier.to_le_bytes());
    }
    for v in [1.0 / p.ombre as f32, 0.0, 0.0] {
        octets.extend_from_slice(&v.to_le_bytes());
    }
    debug_assert_eq!(octets.len(), OCTETS_EN_TETE);
    for rang in 0..p.lumieres {
        let l = lumiere(rang, p.lumieres, temps);
        for v in l
            .position
            .into_iter()
            .chain([l.rayon])
            .chain(l.couleur)
            .chain([l.intensite])
        {
            octets.extend_from_slice(&v.to_le_bytes());
        }
    }
    octets.resize(OCTETS_CONSTANTES, 0);
    octets
}

/// Les indices du terrain : `(r + 1)²` sommets générés par le shader, deux triangles par carré.
#[must_use]
pub fn indices_du_terrain(resolution: u32) -> Vec<u32> {
    let rangee = resolution + 1;
    (0..resolution)
        .flat_map(|z| (0..resolution).map(move |x| z * rangee + x))
        .flat_map(|i0| {
            let i2 = i0 + rangee;
            [i0, i2, i0 + 1, i0 + 1, i2, i2 + 1]
        })
        .collect()
}

/// Le cube unité des tours et des rochers : sommets (position, normale) puis indices, 4 sommets par face.
#[must_use]
pub fn cube() -> (Vec<f32>, Vec<u16>) {
    let faces: [(Vec3, Vec3); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
    ];
    let mut sommets = Vec::with_capacity(24 * 6);
    let mut indices = Vec::with_capacity(36);
    for (base, (normale, haut)) in (0_u16..).step_by(4).zip(faces) {
        let droite = vectoriel(haut, normale);
        for (cote, montee) in [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)] {
            for ((n, d), h) in normale.iter().zip(droite).zip(haut) {
                sommets.push(n * 0.5 + d * cote + h * montee);
            }
            sommets.extend_from_slice(&normale);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    (sommets, indices)
}

/// Le plus grand rectangle aux proportions du rendu, centré dans l'écran : `(x, y, largeur, hauteur)`.
#[must_use]
pub fn cadrer(source: (u32, u32), ecran: (u32, u32)) -> (f32, f32, f32, f32) {
    let echelle = (ecran.0 as f32 / source.0 as f32).min(ecran.1 as f32 / source.1 as f32);
    let (largeur, hauteur) = (source.0 as f32 * echelle, source.1 as f32 * echelle);
    (
        (ecran.0 as f32 - largeur) / 2.0,
        (ecran.1 as f32 - hauteur) / 2.0,
        largeur,
        hauteur,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proche(a: &Mat4, b: &Mat4) -> bool {
        a.as_flattened()
            .iter()
            .zip(b.as_flattened())
            .all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn l_inverse_redonne_l_identite() {
        let identite = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let m = produit(
            &regarder([10.0, 5.0, 3.0], [0.0; 3], [0.0, 1.0, 0.0]),
            &perspective(PI / 3.0, 16.0 / 9.0, 0.5, 200.0),
        );
        assert!(proche(&produit(&m, &inverse(&m)), &identite));
        assert_eq!(inverse(&[[0.0; 4]; 4]), [[0.0; 4]; 4]);
    }

    #[test]
    fn le_tampon_a_la_taille_et_la_disposition_des_shaders() {
        let octets = constantes(&Prereglage::ELEVE, 7.5, 16.0 / 9.0);
        assert_eq!(octets.len(), OCTETS_CONSTANTES);
        let reel = |position: usize| f32::from_le_bytes(octets[position..position + 4].try_into().unwrap());
        let entier = |position: usize| u32::from_le_bytes(octets[position..position + 4].try_into().unwrap());
        assert_eq!(reel(204), 7.5, "temps après l'œil");
        assert_eq!(reel(220), TAILLE_TERRAIN);
        assert_eq!(reel(252), Prereglage::ELEVE.brume);
        assert_eq!(entier(256), 64, "nombre de lumières");
        assert_eq!(entier(272), 170, "grille");
        assert_eq!(reel(OCTETS_EN_TETE + 12), 38.0, "rayon de la première lumière");
    }

    #[test]
    fn le_terrain_et_le_cube_ont_les_bonnes_tailles() {
        let indices = indices_du_terrain(2);
        assert_eq!(indices.len(), 24);
        assert_eq!(&indices[..6], [0, 3, 1, 1, 3, 4]);
        assert_eq!(indices.iter().max(), Some(&8));
        let (sommets, indices) = cube();
        assert_eq!((sommets.len(), indices.len()), (24 * 6, 36));
        assert_eq!(indices.iter().max(), Some(&23));
        assert!(sommets.iter().all(|v| v.abs() <= 1.0));
    }

    #[test]
    fn le_cadrage_garde_les_proportions() {
        assert_eq!(cadrer((1920, 1080), (3840, 2160)), (0.0, 0.0, 3840.0, 2160.0));
        assert_eq!(cadrer((1920, 1080), (2560, 1600)), (0.0, 80.0, 2560.0, 1440.0));
    }
}
