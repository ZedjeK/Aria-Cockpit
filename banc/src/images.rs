//! La vérification des images : une image de contrôle (toujours le même instant de la scène) est calculée après la
//! chauffe, puis recalculée régulièrement. Sur une carte stable, elle est identique au bit près. En cas d'écart,
//! l'image est recalculée aussitôt :
//! - même résultat que l'image fautive : calcul différent mais stable (le pilote a réoptimisé ses shaders), elle
//!   devient la référence ;
//! - sinon : erreur de calcul, typique d'un réglage instable.

/// Le suivi des images de contrôle d'une passe. Pixels RGBA, ligne après ligne.
#[derive(Debug, Default)]
pub struct Verification {
    reference: Option<Vec<u8>>,
    pub verifications: u32,
    pub erreurs: u32,
    /// Références remplacées après contre-vérification.
    pub references_ajustees: u32,
    pub pixels_differents_max: u64,
}

/// Pixels (4 octets) dont au moins une composante diffère.
#[must_use]
pub fn pixels_differents(a: &[u8], b: &[u8]) -> u64 {
    if a.len() != b.len() {
        return u64::try_from(a.len().max(b.len()) / 4).unwrap_or(u64::MAX);
    }
    if a == b {
        return 0;
    }
    let differents = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(x, y)| x != y)
        .count();
    u64::try_from(differents).unwrap_or(u64::MAX)
}

impl Verification {
    /// Reçoit une image de contrôle ; la première devient la référence. `recalculer` refait l'image pour la
    /// contre-vérification d'un écart.
    ///
    /// # Errors
    /// Celle de `recalculer`.
    pub fn controler<E>(
        &mut self,
        image: Vec<u8>,
        recalculer: impl FnOnce() -> Result<Vec<u8>, E>,
    ) -> Result<(), E> {
        let Some(reference) = &self.reference else {
            self.reference = Some(image);
            return Ok(());
        };
        self.verifications += 1;
        let differents = pixels_differents(reference, &image);
        if differents == 0 {
            return Ok(());
        }
        let encore = recalculer()?;
        if pixels_differents(&image, &encore) == 0 {
            self.references_ajustees += 1;
            self.reference = Some(encore);
            return Ok(());
        }
        let differents = differents.max(pixels_differents(reference, &encore));
        self.erreurs += 1;
        self.pixels_differents_max = self.pixels_differents_max.max(differents);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    fn image(valeur: u8) -> Vec<u8> {
        vec![valeur, 0, 0, 255, 1, 1, 1, 255]
    }

    fn controler(v: &mut Verification, vue: u8, encore: u8) {
        v.controler(image(vue), || Ok::<_, Infallible>(image(encore)))
            .unwrap();
    }

    #[test]
    fn une_image_identique_ne_compte_aucune_erreur() {
        let mut v = Verification::default();
        controler(&mut v, 5, 0);
        controler(&mut v, 5, 0);
        assert_eq!((v.verifications, v.erreurs, v.references_ajustees), (1, 0, 0));
    }

    #[test]
    fn un_ecart_qui_se_reproduit_devient_la_reference() {
        let mut v = Verification::default();
        controler(&mut v, 5, 0);
        controler(&mut v, 6, 6);
        controler(&mut v, 6, 0);
        assert_eq!((v.verifications, v.erreurs, v.references_ajustees), (2, 0, 1));
    }

    #[test]
    fn un_ecart_qui_ne_se_reproduit_pas_est_une_erreur() {
        let mut v = Verification::default();
        controler(&mut v, 5, 0);
        controler(&mut v, 6, 5);
        assert_eq!((v.erreurs, v.pixels_differents_max), (1, 1));
    }

    #[test]
    fn des_tailles_differentes_comptent_tous_les_pixels() {
        assert_eq!(pixels_differents(&[0; 8], &[0; 16]), 4);
    }
}
