//! Désactiver un programme ou une application du Store au démarrage, comme le Gestionnaire des tâches et les
//! Paramètres de Windows : rien n'est désinstallé, et tout se réactive.

use aria_pc::demarrage::{
    APPROUVES, Programme, Source, TACHE_ACTIVEE, TACHE_DESACTIVEE_PAR_L_UTILISATEUR, TACHES_DU_STORE,
    approuve, decouper_tache, tache_demarre, tache_notee_activee, tache_reglable, valeur_approuvee,
};

use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::systeme::{Donnee, Issue, Ruche, Systeme};

const ACTIVE: &str = "enabled";
const DESACTIVE: &str = "disabled";

/// Écart entre les époques de FILETIME (1601) et d'Unix (1970), en secondes.
const ECART_FILETIME: u64 = 11_644_473_600;

fn etat(actif: bool) -> Valeur {
    if actif {
        Valeur::nouvelle(ACTIVE, "Activé")
    } else {
        Valeur::nouvelle(DESACTIVE, "Désactivé")
    }
}

fn maintenant_unix() -> u64 {
    u64::try_from(aria_pc::diagnostic::maintenant().unix_timestamp()).unwrap_or(0)
}

struct Demarrage {
    fiche: Fiche,
    source: Source,
    nom: String,
    motif: String,
}

impl Demarrage {
    fn ruche(&self) -> Ruche {
        if self.source.pour_tous() {
            Ruche::Machine
        } else {
            Ruche::Utilisateur
        }
    }

    /// La clé de la tâche du Store, et celle de sa famille.
    fn tache(&self) -> Issue<(String, String)> {
        let (famille, tache) = decouper_tache(&self.nom)
            .ok_or_else(|| format!("Tâche de démarrage inattendue : {}", self.nom))?;
        let famille = format!(r"{TACHES_DU_STORE}\{famille}");
        Ok((format!(r"{famille}\{tache}"), famille))
    }

    fn mot(systeme: &dyn Systeme, cle: &str, nom: &str) -> Option<u32> {
        match systeme.lire(Ruche::Utilisateur, cle, nom) {
            Some(Donnee::Mot(v)) => Some(v),
            _ => None,
        }
    }

    fn actif(&self, systeme: &dyn Systeme) -> Issue<bool> {
        if self.source == Source::Store {
            let (cle, famille) = self.tache()?;
            let ouverte = !systeme
                .sous_cles(Ruche::Utilisateur, &format!(r"{famille}\HAM\AUI"))
                .is_empty();
            let activee = Self::mot(systeme, &cle, "UserEnabledStartupOnce").is_some_and(|v| v != 0);
            return Ok(Self::mot(systeme, &cle, "State").is_some_and(|e| tache_demarre(e, ouverte, activee)));
        }
        let cle = format!(r"{APPROUVES}\{}", self.source.approbation());
        let valeur = match systeme.lire(self.ruche(), &cle, &self.nom) {
            Some(Donnee::Octets(o)) => Some(o),
            _ => None,
        };
        Ok(approuve(valeur.as_deref()))
    }

    fn regler_la_tache(&self, systeme: &dyn Systeme, actif: bool) -> Issue {
        let (cle, _) = self.tache()?;
        let etat = Self::mot(systeme, &cle, "State")
            .ok_or("Tâche de démarrage introuvable : l'application n'est plus installée.")?;
        if !tache_reglable(etat) {
            return Err(
                "Cette tâche de démarrage est imposée par une stratégie : elle ne se change pas ici."
                    .to_owned(),
            );
        }
        if tache_notee_activee(etat) == actif {
            return Ok(());
        }
        if !actif {
            systeme.ecrire(
                Ruche::Utilisateur,
                &cle,
                "LastDisabledTime",
                &Donnee::Long(maintenant_unix()),
            )?;
        }
        let voulu = if actif {
            TACHE_ACTIVEE
        } else {
            TACHE_DESACTIVEE_PAR_L_UTILISATEUR
        };
        systeme.ecrire(Ruche::Utilisateur, &cle, "State", &Donnee::Mot(voulu))
    }
}

impl Reglage for Demarrage {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        self.actif(systeme).map(etat)
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: etat(false),
            motif: self.motif.clone(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        matches!(brut, ACTIVE | DESACTIVE).then(|| etat(brut == ACTIVE).affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let actif = match brut {
            ACTIVE => true,
            DESACTIVE => false,
            _ => return Err(format!("État de démarrage inconnu : {brut}")),
        };
        if self.source == Source::Store {
            return self.regler_la_tache(systeme, actif);
        }
        let filetime = maintenant_unix()
            .saturating_add(ECART_FILETIME)
            .saturating_mul(10_000_000);
        systeme.ecrire(
            self.ruche(),
            &format!(r"{APPROUVES}\{}", self.source.approbation()),
            &self.nom,
            &Donnee::Octets(valeur_approuvee(actif, filetime)),
        )
    }
}

/// Un réglage par programme qu'on peut désactiver ; aucun n'est coché d'office.
pub(crate) fn reglages(programmes: &[Programme]) -> Vec<Box<dyn Reglage>> {
    programmes
        .iter()
        .filter(|p| !p.garde())
        .map(|p| {
            let mut fiche = Fiche::nouvelle(
                format!("startup.{}.{}", p.source.cle(), p.nom),
                p.affiche.clone(),
                Categorie::Demarrage,
            );
            fiche.coche = false;
            fiche.droits = p.source.pour_tous();
            let ou = if p.source.pour_tous() {
                "tous les comptes"
            } else {
                "ton compte"
            };
            let motif = p
                .editeur
                .as_ref()
                .map_or_else(|| ou.to_owned(), |e| format!("{e} · {ou}"));
            Box::new(Demarrage {
                fiche,
                source: p.source,
                nom: p.nom.clone(),
                motif,
            }) as Box<dyn Reglage>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faux::Faux;

    fn programme(source: Source, nom: &str) -> Programme {
        Programme {
            source,
            nom: nom.to_owned(),
            affiche: nom.to_owned(),
            ..Programme::default()
        }
    }

    #[test]
    fn un_programme_se_desactive_comme_dans_le_gestionnaire_des_taches() {
        let faux = Faux::default();
        let reglages = reglages(&[programme(Source::Machine32, "Outil")]);
        let outil = &reglages[0];
        assert_eq!(outil.fiche().id, "startup.machine32.Outil");
        assert!(!outil.fiche().coche);
        assert_eq!(outil.lire(&faux).unwrap().brut, ACTIVE);
        outil.appliquer(&faux, DESACTIVE).unwrap();
        let cle = format!(r"{APPROUVES}\Run32");
        let Some(Donnee::Octets(valeur)) = faux.valeur(Ruche::Machine, &cle, "Outil") else {
            panic!("valeur absente");
        };
        assert_eq!((valeur.len(), valeur[0]), (12, 3));
        assert_eq!(outil.lire(&faux).unwrap().brut, DESACTIVE);
        outil.appliquer(&faux, ACTIVE).unwrap();
        assert_eq!(outil.lire(&faux).unwrap().brut, ACTIVE);
    }

    #[test]
    fn une_tache_du_store_ecrit_ce_qu_ecrivent_les_parametres() {
        let faux = Faux::default();
        let cle = format!(r"{TACHES_DU_STORE}\Famille\Tache");
        faux.poser(Ruche::Utilisateur, &cle, "State", Donnee::Mot(TACHE_ACTIVEE));
        faux.poser(Ruche::Utilisateur, &cle, "UserEnabledStartupOnce", Donnee::Mot(1));
        let reglages = reglages(&[programme(Source::Store, "Famille!Tache")]);
        let tache = &reglages[0];
        assert_eq!(tache.lire(&faux).unwrap().brut, ACTIVE);
        tache.appliquer(&faux, DESACTIVE).unwrap();
        assert_eq!(
            faux.valeur(Ruche::Utilisateur, &cle, "State"),
            Some(Donnee::Mot(TACHE_DESACTIVEE_PAR_L_UTILISATEUR))
        );
        assert!(matches!(
            faux.valeur(Ruche::Utilisateur, &cle, "LastDisabledTime"),
            Some(Donnee::Long(t)) if t > 0
        ));
        tache.appliquer(&faux, ACTIVE).unwrap();
        assert_eq!(tache.lire(&faux).unwrap().brut, ACTIVE);
    }

    #[test]
    fn une_tache_imposee_ou_disparue_est_laissee() {
        let faux = Faux::default();
        let reglages = reglages(&[
            programme(Source::Store, "Famille!Imposee"),
            programme(Source::Store, "Famille!Absente"),
            programme(Source::Store, r"Famille\..!Ailleurs"),
        ]);
        let cle = format!(r"{TACHES_DU_STORE}\Famille\Imposee");
        faux.poser(Ruche::Utilisateur, &cle, "State", Donnee::Mot(4));
        assert!(
            reglages[0]
                .appliquer(&faux, DESACTIVE)
                .is_err_and(|e| e.contains("stratégie"))
        );
        assert!(
            reglages[1]
                .appliquer(&faux, ACTIVE)
                .is_err_and(|e| e.contains("introuvable"))
        );
        assert!(reglages[2].appliquer(&faux, ACTIVE).is_err());
        assert_eq!(faux.etat().registre.len(), 1);
    }
}
