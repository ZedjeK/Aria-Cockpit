//! Tous les réglages qu'Aria propose à ce PC.
//!
//! Pas encore ici : le réglage de la carte graphique.

use aria_pc::profil::Profil;

use crate::moteur::Reglage;
use crate::systeme::Systeme;
use crate::{applis, charge, confidentialite, demarrage, nvidia, windows_reglages};

/// Les réglages, dans l'ordre des pages. `systeme` sert à ne proposer que ce qui existe sur ce PC.
#[must_use]
pub fn catalogue(profil: &Profil, systeme: &dyn Systeme) -> Vec<Box<dyn Reglage>> {
    let mut tous = windows_reglages::reglages(profil);
    tous.extend(nvidia::reglages(profil));
    tous.extend(confidentialite::reglages(profil, systeme));
    tous.extend(demarrage::reglages(&profil.demarrage));
    tous.extend(charge::reglages(
        profil.limite_de_charge.as_ref().map(|l| l.fabricant),
    ));
    tous.extend(applis::reglages());
    tous
}
