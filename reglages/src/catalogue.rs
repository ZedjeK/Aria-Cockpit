//! Tous les réglages qu'Aria propose à ce PC.
//!
//! Le réglage de la carte graphique se fait dans sa page ; il n'est ici que pour pouvoir être restauré.

use std::path::Path;

use aria_pc::profil::Profil;

use crate::moteur::Reglage;
use crate::systeme::Systeme;
use crate::{applis, charge, confidentialite, demarrage, gpu, nvidia, windows_reglages};

/// Les réglages, dans l'ordre des pages. `systeme` sert à ne proposer que ce qui existe sur ce PC.
#[must_use]
pub fn catalogue(profil: &Profil, systeme: &dyn Systeme, donnees: &Path) -> Vec<Box<dyn Reglage>> {
    let mut tous = windows_reglages::reglages(profil);
    tous.extend(nvidia::reglages(profil));
    if profil.carte_nvidia().is_some() {
        tous.push(gpu::reglage(donnees));
    }
    tous.extend(confidentialite::reglages(profil, systeme));
    tous.extend(demarrage::reglages(&profil.demarrage));
    let lue = profil.limite_de_charge.as_ref().map(|l| l.fabricant);
    tous.extend(charge::reglages(lue.or(profil.limite_a_lire), lue.is_none()));
    tous.extend(applis::reglages());
    tous
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faux::Faux;

    /// Ce qui ne s'écrit qu'avec les droits administrateur : la ruche de la machine, les stratégies (même celles du
    /// compte), les services et la veille prolongée. Un réglage non marqué échouerait depuis l'interface.
    #[test]
    fn tout_reglage_qui_ecrit_ce_qui_demande_les_droits_est_marque() {
        let profil = Profil::default();
        let mut vus = 0;
        for reglage in catalogue(&profil, &Faux::default(), Path::new("")) {
            let faux = Faux::default();
            faux.etat().hibernation = Some(1);
            faux.etat().plan = "381b4222-f694-41f0-9685-ff5bb260df2e".to_owned();
            let Ok(cible) = reglage.cible(&faux) else { continue };
            if reglage.appliquer(&faux, &cible.valeur.brut).is_err() {
                continue;
            }
            let etat = faux.etat();
            let machine = etat.registre.keys().any(|(ruche, cle, _)| {
                // Le rang 1 du Windows imité est la ruche de la machine.
                *ruche == 1 || cle.contains(r"\policies\")
            });
            if machine || !etat.services.is_empty() || etat.hibernation != Some(1) {
                vus += 1;
                assert!(reglage.fiche().droits, "{}", reglage.fiche().id);
            }
        }
        assert!(vus > 10, "le catalogue d'essai ne couvre rien : {vus}");
    }
}
