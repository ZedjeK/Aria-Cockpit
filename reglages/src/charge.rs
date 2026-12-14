//! La limite de charge de la batterie, écrite dans le BIOS Dell ou HP : elle reste après un redémarrage, sans tâche
//! planifiée ni pilote.

use aria_pc::charge::{Fabricant, ModeDell, hp_affiche, hp_recevable};

use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::systeme::{Issue, Systeme};

const ILLISIBLE: &str = "Limite de charge illisible dans le BIOS.";

struct Charge {
    fiche: Fiche,
    fabricant: Fabricant,
}

impl Reglage for Charge {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        match systeme.limite_de_charge(self.fabricant) {
            None => Some("Ce portable n'expose pas sa limite de charge à Windows.".to_owned()),
            Some(limite) => limite.blocage,
        }
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let limite = systeme.limite_de_charge(self.fabricant).ok_or(ILLISIBLE)?;
        Ok(Valeur::nouvelle(limite.brut, limite.affiche))
    }

    fn cible(&self, systeme: &dyn Systeme) -> Issue<Cible> {
        let limite = systeme.limite_de_charge(self.fabricant).ok_or(ILLISIBLE)?;
        if limite.protege {
            return Ok(Cible {
                valeur: Valeur::nouvelle(limite.brut, limite.affiche),
                motif: "Déjà réglée pour ménager la batterie.".to_owned(),
            });
        }
        let recommandee = limite
            .recommandee
            .ok_or("Ce BIOS ne propose pas de mode qui ménage la batterie.")?;
        let affiche = self.decrire(&recommandee).ok_or(ILLISIBLE)?;
        let comment = match self.fabricant {
            Fabricant::Dell => "La charge s'arrête à 80 % et ne reprend que sous 50 %, par le BIOS Dell.",
            Fabricant::Hp => "Mode « Battery Health Manager » du BIOS HP qui plafonne la charge.",
        };
        Ok(Cible {
            valeur: Valeur::nouvelle(recommandee, affiche),
            motif: format!(
                "Une batterie qui reste pleine s'use bien plus vite, surtout sur un portable souvent branché. {comment}"
            ),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        match self.fabricant {
            Fabricant::Dell => ModeDell::depuis_brut(brut).map(|m| m.affiche()),
            Fabricant::Hp => hp_recevable(brut).then(|| hp_affiche(brut)),
        }
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let refus = || format!("Mode de charge refusé : {brut}");
        match self.fabricant {
            Fabricant::Dell => {
                let cible = ModeDell::depuis_brut(brut).ok_or_else(refus)?;
                let actuel = systeme
                    .limite_de_charge(self.fabricant)
                    .and_then(|l| l.dell)
                    .ok_or(ILLISIBLE)?;
                for (attribut, valeur) in actuel.etapes(&cible) {
                    systeme.ecrire_bios_dell(attribut, &valeur)?;
                }
                Ok(())
            }
            Fabricant::Hp => {
                if !hp_recevable(brut) {
                    return Err(refus());
                }
                systeme.ecrire_bios_hp(brut)
            }
        }
    }
}

/// Le réglage, sur un portable dont le BIOS expose sa limite.
pub(crate) fn reglages(fabricant: Option<Fabricant>) -> Vec<Box<dyn Reglage>> {
    fabricant
        .into_iter()
        .map(|fabricant| {
            let fiche = Fiche::nouvelle(
                "battery.chargelimit",
                "Limite de charge de la batterie",
                Categorie::Batterie,
            )
            .avec_les_droits();
            Box::new(Charge { fiche, fabricant }) as Box<dyn Reglage>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use aria_pc::charge::LimiteDeCharge;

    use super::*;
    use crate::faux::Faux;
    use crate::moteur::ligne;

    fn dell(mode: &str, reprise: u32, arret: u32) -> LimiteDeCharge {
        LimiteDeCharge::chez_dell(
            ModeDell {
                mode: mode.to_owned(),
                reprise,
                arret,
            },
            false,
        )
    }

    #[test]
    fn un_dell_en_charge_standard_se_voit_proposer_80_pour_cent() {
        let faux = Faux::default();
        faux.etat().charge = Some(dell("Standard", 50, 90));
        let reglages = reglages(Some(Fabricant::Dell));
        let reglage = &reglages[0];
        let vue = ligne(reglage.as_ref(), &faux);
        assert!(vue.a_changer());
        assert_eq!(vue.cible.unwrap().valeur.brut, "Custom:50-80");
        reglage.appliquer(&faux, "Custom:50-80").unwrap();
        assert_eq!(
            faux.etat().bios,
            ["CustomChargeStop=80", "PrimaryBattChargeCfg=Custom"]
        );
    }

    #[test]
    fn une_batterie_deja_menagee_ou_un_bios_verrouille_n_ecrit_rien() {
        let faux = Faux::default();
        let reglages = reglages(Some(Fabricant::Dell));
        faux.etat().charge = Some(dell("PrimAcUse", 0, 0));
        assert!(!ligne(reglages[0].as_ref(), &faux).a_changer());
        faux.etat().charge = Some(LimiteDeCharge::chez_dell(ModeDell::recommande(), true));
        let vue = ligne(reglages[0].as_ref(), &faux);
        assert!(vue.sans_objet.is_some_and(|s| s.contains("Mot de passe")));
        assert!(reglages[0].appliquer(&faux, "Custom:10-20").is_err());
        assert!(faux.etat().bios.is_empty());
    }
}
