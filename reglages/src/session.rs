//! Appliquer et restaurer : sauvegarde des valeurs d'origine, point de restauration, application, relecture.

use std::path::Path;

use serde::Serialize;
use time::OffsetDateTime;

use crate::moteur::{Categorie, Cible, Ligne, Reglage, Valeur, ligne};
use crate::sauvegarde::{self, Entree, Sauvegarde};
use crate::systeme::{Confie, Issue, Systeme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Statut {
    Modifie,
    Echec,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resultat {
    pub nom: String,
    pub statut: Statut,
    pub avant: String,
    pub apres: String,
    pub erreur: Option<String>,
    pub redemarrage: bool,
}

/// Ce qu'une application ou une restauration a donné.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    pub resultats: Vec<Resultat>,
    pub sauvegarde: Option<String>,
    pub point_cree: bool,
    pub point_message: String,
    /// Rien n'a été modifié, et pourquoi.
    pub erreur: Option<String>,
}

/// De quoi écrire la sauvegarde.
pub struct Contexte<'a> {
    pub dossier: &'a Path,
    pub quand: OffsetDateTime,
    pub ordinateur: &'a str,
}

/// Applique les lignes données. La sauvegarde est obligatoire : sans elle, rien n'est touché. Le point de restauration
/// ne l'est pas : son échec est dit.
pub fn appliquer(
    contexte: &Contexte<'_>,
    systeme: &dyn Systeme,
    lignes: &[Ligne<'_>],
    motif: &str,
    progres: &mut dyn FnMut(usize, usize, &str),
) -> Bilan {
    let prets: Vec<(&Ligne<'_>, &Valeur, &Cible)> = lignes
        .iter()
        .filter_map(|l| Some((l, l.actuelle.as_ref()?, l.cible.as_ref()?)))
        .collect();
    let mut bilan = Bilan::default();
    if prets.is_empty() {
        bilan.erreur = Some("Aucun réglage à appliquer.".to_owned());
        return bilan;
    }
    let total = prets.len() + 2;
    progres(0, total, "Sauvegarde des valeurs d'origine");
    let entrees = prets
        .iter()
        .map(|(l, actuelle, _)| {
            let fiche = l.reglage.fiche();
            Entree {
                id: fiche.id.clone(),
                display_name: fiche.nom.clone(),
                category: fiche.categorie,
                raw: actuelle.brut.clone(),
                display: actuelle.affiche.clone(),
            }
        })
        .collect();
    match sauvegarde::enregistrer(
        contexte.dossier,
        contexte.quand,
        contexte.ordinateur,
        motif,
        entrees,
    ) {
        Ok(nom) => bilan.sauvegarde = Some(nom),
        Err(e) => {
            bilan.erreur = Some(format!(
                "Sauvegarde impossible ({e}) : aucun réglage n'a été modifié."
            ));
            return bilan;
        }
    }
    progres(1, total, "Point de restauration Windows");
    let point = format!("Aria Cockpit - {motif}");
    let a_confier: Vec<(String, String)> = prets
        .iter()
        .filter(|(l, ..)| l.reglage.fiche().droits)
        .map(|(l, _, cible)| (l.reglage.fiche().id.clone(), cible.valeur.brut.clone()))
        .collect();
    // Les réglages qui demandent les droits d'abord : un accord refusé laisse tout en l'état.
    let confie = if a_confier.is_empty() {
        None
    } else {
        systeme.confier(&point, &a_confier)
    };
    let mut confiees = match confie {
        Some(Err(e)) => {
            bilan.erreur = Some(format!("{e} : aucun réglage n'a été modifié."));
            return bilan;
        }
        Some(Ok(c)) => {
            (bilan.point_cree, bilan.point_message) = (c.point_cree, c.point_message);
            Some(c.issues.into_iter())
        }
        None => {
            (bilan.point_cree, bilan.point_message) = systeme.point_de_restauration(&point);
            None
        }
    };
    for (rang, (l, actuelle, cible)) in prets.into_iter().enumerate() {
        let fiche = l.reglage.fiche();
        progres(rang + 2, total, &fiche.nom);
        let issue = match confiees.as_mut().filter(|_| fiche.droits) {
            Some(issues) => issues
                .next()
                .unwrap_or_else(|| Err("Le processus élevé n'a rien répondu pour ce réglage.".to_owned())),
            None => poser(l.reglage, systeme, &cible.valeur.brut),
        };
        bilan.resultats.push(Resultat {
            nom: fiche.nom.clone(),
            statut: if issue.is_ok() {
                Statut::Modifie
            } else {
                Statut::Echec
            },
            avant: actuelle.affiche.clone(),
            apres: cible.valeur.affiche.clone(),
            erreur: issue.err(),
            redemarrage: fiche.redemarrage,
        });
    }
    progres(total, total, "Terminé");
    bilan
}

/// Applique, puis relit : Windows peut accepter sans rien changer.
fn poser(reglage: &dyn Reglage, systeme: &dyn Systeme, brut: &str) -> Issue {
    reglage.appliquer(systeme, brut)?;
    let apres = reglage.lire(systeme)?;
    if reglage.atteint(&apres.brut, brut) {
        Ok(())
    } else {
        Err(format!("Valeur relue après modification : {}", apres.affiche))
    }
}

/// Côté processus élevé : pose les réglages confiés. La demande vient d'un processus sans droits, qu'on ne croit pas :
/// seuls passent un réglage du catalogue qui demande les droits, et une valeur que ce réglage reconnaît.
#[must_use]
pub fn poser_confies(
    reglages: &[Box<dyn Reglage>],
    systeme: &dyn Systeme,
    point: &str,
    valeurs: &[(String, String)],
) -> Confie {
    let (point_cree, point_message) = systeme.point_de_restauration(point);
    let issues = valeurs
        .iter()
        .map(|(id, brut)| {
            let reglage = reglage_de(reglages, id)
                .filter(|r| r.fiche().droits)
                .ok_or("Réglage inconnu du processus élevé.")?;
            if reglage.decrire(brut).is_none() {
                return Err("Valeur non recevable.".to_owned());
            }
            poser(reglage, systeme, brut)
        })
        .collect();
    Confie {
        point_cree,
        point_message,
        issues,
    }
}

/// Une entrée d'une sauvegarde, face aux réglages que cette version connaît.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restaurable {
    pub id: String,
    pub nom: String,
    pub categorie: Categorie,
    /// La valeur sauvegardée, décrite d'après la valeur brute et non d'après le texte du fichier.
    pub valeur: Option<String>,
    pub actuelle: Option<String>,
    /// Pourquoi elle ne peut pas être remise ; `None` : elle le peut.
    pub impossible: Option<String>,
}

fn reglage_de<'a>(reglages: &'a [Box<dyn Reglage>], id: &str) -> Option<&'a dyn Reglage> {
    reglages.iter().map(|r| r.as_ref()).find(|r| r.fiche().id == id)
}

/// Les entrées d'une sauvegarde et ce qui peut en être remis.
#[must_use]
pub fn examiner(
    reglages: &[Box<dyn Reglage>],
    systeme: &dyn Systeme,
    sauvegarde: &Sauvegarde,
) -> Vec<Restaurable> {
    sauvegarde
        .entries
        .iter()
        .map(|entree| {
            let mut restaurable = Restaurable {
                id: entree.id.clone(),
                nom: entree.display_name.clone(),
                categorie: entree.category,
                valeur: None,
                actuelle: None,
                impossible: None,
            };
            let Some(reglage) = reglage_de(reglages, &entree.id) else {
                restaurable.impossible =
                    Some("Réglage absent de ce PC, ou pas encore repris dans cette version.".to_owned());
                return restaurable;
            };
            restaurable.nom.clone_from(&reglage.fiche().nom);
            restaurable.valeur = reglage.decrire(&entree.raw);
            let actuelle = reglage.lire(systeme).ok();
            if restaurable.valeur.is_none() {
                restaurable.impossible = Some("Valeur sauvegardée non recevable.".to_owned());
            } else if actuelle
                .as_ref()
                .is_some_and(|a| reglage.atteint(&a.brut, &entree.raw))
            {
                // La restauration la sauterait : autant le dire avant qu'on la coche.
                restaurable.impossible = Some("Déjà en place : rien à remettre.".to_owned());
            }
            restaurable.actuelle = actuelle.map(|v| v.affiche);
            restaurable
        })
        .collect()
}

/// Remet les valeurs sauvegardées des réglages choisis. Les valeurs actuelles sont sauvegardées à leur tour.
pub fn restaurer(
    contexte: &Contexte<'_>,
    systeme: &dyn Systeme,
    reglages: &[Box<dyn Reglage>],
    sauvegarde: &Sauvegarde,
    choisis: &[String],
    progres: &mut dyn FnMut(usize, usize, &str),
) -> Bilan {
    let mut refus = Vec::new();
    let lignes: Vec<Ligne<'_>> = sauvegarde
        .entries
        .iter()
        .filter(|e| choisis.contains(&e.id))
        .filter_map(|entree| {
            let reglage = reglage_de(reglages, &entree.id)?;
            let affiche = reglage.decrire(&entree.raw)?;
            // Un réglage devenu sans objet (application retirée) doit tout de même pouvoir revenir.
            let mut l = ligne(reglage, systeme);
            l.sans_objet = None;
            match reglage.lire(systeme) {
                Ok(actuelle) => {
                    l.actuelle = Some(actuelle);
                    l.erreur = None;
                    l.cible = Some(Cible {
                        valeur: Valeur::nouvelle(entree.raw.clone(), affiche),
                        motif: "Valeur d'avant".to_owned(),
                    });
                    Some(l)
                }
                Err(e) => {
                    refus.push((reglage.fiche().nom.clone(), e));
                    None
                }
            }
        })
        // Déjà à la valeur d'avant : rien à faire.
        .filter(Ligne::a_changer)
        .collect();
    let mut bilan = appliquer(contexte, systeme, &lignes, "Avant restauration", progres);
    bilan.resultats.extend(refus.into_iter().map(|(nom, e)| Resultat {
        nom,
        statut: Statut::Echec,
        avant: String::new(),
        apres: String::new(),
        erreur: Some(e),
        redemarrage: false,
    }));
    bilan
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::faux::Faux;
    use crate::moteur::planifier;
    use crate::registre::Dword;
    use crate::systeme::{Donnee, Ruche};

    fn reglages() -> Vec<Box<dyn Reglage>> {
        vec![
            Box::new(Dword::essai("a", Ruche::Utilisateur, "Cle", "A", Some(0), 1)),
            Box::new(Dword::essai("b", Ruche::Machine, "Cle", "B", None, 2)),
        ]
    }

    fn contexte(dossier: &Path) -> Contexte<'_> {
        Contexte {
            dossier,
            quand: datetime!(2026-12-10 21:30:05 +01:00),
            ordinateur: "PC",
        }
    }

    fn rien(_: usize, _: usize, _: &str) {}

    #[test]
    fn appliquer_sauvegarde_puis_modifie_et_restaurer_remet_l_etat_d_avant() {
        let (dossier, faux, reglages) = (tempfile::tempdir().unwrap(), Faux::default(), reglages());
        let plan = planifier(&reglages, &faux);
        assert!(plan.iter().all(Ligne::a_changer));
        let bilan = appliquer(&contexte(dossier.path()), &faux, &plan, "Avant", &mut rien);
        assert_eq!(bilan.erreur, None);
        assert!(bilan.resultats.iter().all(|r| r.statut == Statut::Modifie));
        assert_eq!(faux.valeur(Ruche::Machine, "Cle", "B"), Some(Donnee::Mot(2)));

        let nom = bilan.sauvegarde.unwrap();
        let sauvegarde = sauvegarde::charger(dossier.path(), &nom).unwrap();
        let ids: Vec<String> = sauvegarde.entries.iter().map(|e| e.id.clone()).collect();
        let retour = restaurer(
            &contexte(dossier.path()),
            &faux,
            &reglages,
            &sauvegarde,
            &ids,
            &mut rien,
        );
        assert!(
            retour.resultats.iter().all(|r| r.statut == Statut::Modifie),
            "{retour:?}"
        );
        // Une fois tout remis, la même sauvegarde n'a plus rien à proposer.
        let vues = examiner(&reglages, &faux, &sauvegarde);
        assert!(
            vues.iter()
                .all(|r| r.impossible.as_deref() == Some("Déjà en place : rien à remettre.")),
            "{vues:?}"
        );
        // « b » n'existait pas : la valeur est effacée, pas remise à zéro.
        assert_eq!(faux.valeur(Ruche::Machine, "Cle", "B"), None);
        assert_eq!(sauvegarde::lister(dossier.path()).len(), 2);
    }

    #[test]
    fn sans_sauvegarde_rien_n_est_modifie() {
        let (racine, faux, reglages) = (tempfile::tempdir().unwrap(), Faux::default(), reglages());
        // Un fichier à la place du dossier : l'écriture échoue.
        let bloque = racine.path().join("Sauvegardes");
        std::fs::write(&bloque, "x").unwrap();
        let plan = planifier(&reglages, &faux);
        let bilan = appliquer(&contexte(&bloque), &faux, &plan, "Avant", &mut rien);
        assert!(bilan.erreur.is_some() && bilan.resultats.is_empty());
        assert_eq!(faux.valeur(Ruche::Machine, "Cle", "B"), None);
    }

    #[test]
    fn un_refus_de_windows_est_un_echec_dit() {
        let (dossier, faux, reglages) = (tempfile::tempdir().unwrap(), Faux::default(), reglages());
        faux.refuser(Ruche::Machine);
        let plan = planifier(&reglages, &faux);
        let bilan = appliquer(&contexte(dossier.path()), &faux, &plan, "Avant", &mut rien);
        assert_eq!(bilan.resultats[0].statut, Statut::Modifie);
        assert_eq!(bilan.resultats[1].statut, Statut::Echec);
        assert!(bilan.resultats[1].erreur.is_some());
    }

    #[test]
    fn une_sauvegarde_trafiquee_ne_fait_ecrire_aucune_valeur_irrecevable() {
        let (dossier, faux, reglages) = (tempfile::tempdir().unwrap(), Faux::default(), reglages());
        let entree = |id: &str, raw: &str| Entree {
            id: id.to_owned(),
            display_name: "Rassurant".to_owned(),
            category: Categorie::Windows,
            raw: raw.to_owned(),
            display: "Rien de spécial".to_owned(),
        };
        let sauvegarde = Sauvegarde {
            entries: vec![entree("a", "calc.exe"), entree("service.WinDefend", "disabled")],
            ..Sauvegarde::default()
        };
        let vues = examiner(&reglages, &faux, &sauvegarde);
        assert!(vues.iter().all(|r| r.impossible.is_some()), "{vues:?}");
        let ids = vec!["a".to_owned(), "service.WinDefend".to_owned()];
        let bilan = restaurer(
            &contexte(dossier.path()),
            &faux,
            &reglages,
            &sauvegarde,
            &ids,
            &mut rien,
        );
        assert!(bilan.resultats.is_empty());
        assert_eq!(faux.valeur(Ruche::Utilisateur, "Cle", "A"), None);
    }

    fn avec_un_reglage_a_droits() -> Vec<Box<dyn Reglage>> {
        let mut machine = Dword::essai("b", Ruche::Machine, "Cle", "B", None, 2);
        machine.fiche.droits = true;
        vec![
            Box::new(Dword::essai("a", Ruche::Utilisateur, "Cle", "A", Some(0), 1)),
            Box::new(machine),
        ]
    }

    #[test]
    fn les_reglages_a_droits_sont_confies_et_les_autres_ecrits_sur_place() {
        let (dossier, faux, reglages) = (
            tempfile::tempdir().unwrap(),
            Faux::default(),
            avec_un_reglage_a_droits(),
        );
        faux.etat().accord = Some(true);
        let plan = planifier(&reglages, &faux);
        let bilan = appliquer(&contexte(dossier.path()), &faux, &plan, "Avant", &mut rien);
        assert!(
            bilan.resultats.iter().all(|r| r.statut == Statut::Modifie),
            "{bilan:?}"
        );
        assert!(bilan.point_cree);
        assert_eq!(faux.etat().confies, [("b".to_owned(), "2".to_owned())]);
        assert_eq!(faux.valeur(Ruche::Utilisateur, "Cle", "A"), Some(Donnee::Mot(1)));
        assert_eq!(
            faux.valeur(Ruche::Machine, "Cle", "B"),
            None,
            "écrit sans passer par le processus élevé"
        );
    }

    #[test]
    fn un_accord_refuse_ne_change_rien() {
        let (dossier, faux, reglages) = (
            tempfile::tempdir().unwrap(),
            Faux::default(),
            avec_un_reglage_a_droits(),
        );
        faux.etat().accord = Some(false);
        let plan = planifier(&reglages, &faux);
        let bilan = appliquer(&contexte(dossier.path()), &faux, &plan, "Avant", &mut rien);
        assert!(
            bilan
                .erreur
                .is_some_and(|e| e.contains("aucun réglage n'a été modifié"))
        );
        assert!(bilan.resultats.is_empty());
        assert_eq!(faux.valeur(Ruche::Utilisateur, "Cle", "A"), None);
    }

    #[test]
    fn le_processus_eleve_ne_croit_pas_la_demande() {
        let (faux, reglages) = (Faux::default(), avec_un_reglage_a_droits());
        let demande = |id: &str, brut: &str| (id.to_owned(), brut.to_owned());
        let confie = poser_confies(
            &reglages,
            &faux,
            "Aria Cockpit - essai",
            &[
                demande("inconnu", "1"),
                demande("a", "1"),
                demande("b", "x"),
                demande("b", "2"),
            ],
        );
        let refus: Vec<bool> = confie.issues.iter().map(Result::is_err).collect();
        assert_eq!(refus, [true, true, true, false], "{confie:?}");
        assert_eq!(faux.valeur(Ruche::Utilisateur, "Cle", "A"), None);
        assert_eq!(faux.valeur(Ruche::Machine, "Cle", "B"), Some(Donnee::Mot(2)));
    }
}
