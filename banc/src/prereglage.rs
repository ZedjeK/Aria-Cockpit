//! Les préréglages graphiques, comme dans un jeu. Le paysage est le même partout : seuls la densité, les ombres,
//! l'éclairage et les effets changent. Les valeurs sont celles du banc C#, pour des mesures comparables.

/// Le plus grand nombre de lumières que le tampon de constantes contient.
pub const LUMIERES_MAX: u32 = 128;

/// Un préréglage graphique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prereglage {
    pub id: &'static str,
    pub nom: &'static str,
    /// Carrés par côté du terrain.
    pub terrain: u32,
    /// Objets par côté : `grille²` instances.
    pub grille: u32,
    /// Côté de la carte d'ombre du soleil, en pixels.
    pub ombre: u32,
    /// Adoucissement des ombres : `(2r + 1)²` échantillons.
    pub rayon_pcf: u32,
    pub lumieres: u32,
    /// Octaves de bruit du détail du sol.
    pub octaves: u32,
    /// Échantillons d'occlusion ambiante (0 : désactivée).
    pub ssao: u32,
    /// Niveaux du halo lumineux (0 : désactivé).
    pub halo: u32,
    pub brume: f32,
}

impl Prereglage {
    pub const FAIBLE: Self = Self {
        id: "faible",
        nom: "Faible",
        terrain: 256,
        grille: 64,
        ombre: 1024,
        rayon_pcf: 0,
        lumieres: 8,
        octaves: 2,
        ssao: 0,
        halo: 0,
        brume: 0.0012,
    };
    pub const MOYEN: Self = Self {
        id: "moyen",
        nom: "Moyen",
        terrain: 512,
        grille: 110,
        ombre: 2048,
        rayon_pcf: 1,
        lumieres: 32,
        octaves: 3,
        ssao: 8,
        halo: 3,
        brume: 0.0009,
    };
    pub const ELEVE: Self = Self {
        id: "eleve",
        nom: "Élevé",
        terrain: 768,
        grille: 170,
        ombre: 4096,
        rayon_pcf: 1,
        lumieres: 64,
        octaves: 4,
        ssao: 12,
        halo: 4,
        brume: 0.0007,
    };
    pub const ULTRA: Self = Self {
        id: "ultra",
        nom: "Ultra",
        terrain: 1024,
        grille: 240,
        ombre: 4096,
        rayon_pcf: 2,
        lumieres: 96,
        octaves: 5,
        ssao: 16,
        halo: 5,
        brume: 0.0005,
    };

    pub const TOUS: [Self; 4] = [Self::FAIBLE, Self::MOYEN, Self::ELEVE, Self::ULTRA];

    /// Le nombre d'objets dessinés.
    #[must_use]
    pub fn objets(&self) -> u32 {
        self.grille * self.grille
    }

    /// « eleve », « élevé », « Ultra »… ; `None` si inconnu.
    #[must_use]
    pub fn trouver(texte: &str) -> Option<Self> {
        let cle = texte.trim().to_lowercase().replace(['é', 'è'], "e");
        Self::TOUS.into_iter().find(|p| p.id == cle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_prereglage_se_trouve_avec_ou_sans_accent() {
        assert_eq!(Prereglage::trouver(" Élevé "), Some(Prereglage::ELEVE));
        assert_eq!(Prereglage::trouver("ULTRA"), Some(Prereglage::ULTRA));
        assert_eq!(Prereglage::trouver("extreme"), None);
    }

    #[test]
    fn chaque_prereglage_tient_dans_le_tampon_des_lumieres() {
        assert!(Prereglage::TOUS.iter().all(|p| p.lumieres <= LUMIERES_MAX));
        assert_eq!(Prereglage::ELEVE.objets(), 28_900);
    }
}
