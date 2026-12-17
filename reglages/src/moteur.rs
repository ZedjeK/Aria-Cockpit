//! Un réglage, son état, sa cible et le plan qui les rassemble. Les identifiants et les valeurs brutes sont ceux de la
//! 0.30 : ses sauvegardes se restaurent telles quelles.

use serde::{Deserialize, Serialize};

use crate::systeme::{Issue, Systeme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Categorie {
    Windows,
    #[serde(rename = "Battery")]
    Batterie,
    Nvidia,
    #[serde(rename = "Privacy")]
    Confidentialite,
    #[serde(rename = "Startup")]
    Demarrage,
    #[serde(rename = "Apps")]
    Applis,
}

/// Une valeur : sa forme brute (comparée et restaurée) et ce qu'on en montre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Valeur {
    pub brut: String,
    pub affiche: String,
}

impl Valeur {
    #[must_use]
    pub fn nouvelle(brut: impl Into<String>, affiche: impl Into<String>) -> Self {
        Self {
            brut: brut.into(),
            affiche: affiche.into(),
        }
    }
}

/// La valeur recommandée, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cible {
    pub valeur: Valeur,
    pub motif: String,
}

/// Ce qui décrit un réglage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fiche {
    pub id: String,
    pub nom: String,
    pub categorie: Categorie,
    /// Prend effet après un redémarrage ou une nouvelle session.
    pub redemarrage: bool,
    /// Coché d'office quand il est proposé.
    pub coche: bool,
    /// Absent de la page quand il ne s'applique pas (application non installée…).
    pub cache_si_sans_objet: bool,
    /// L'écrire demande les droits administrateur : l'interface le confie au processus élevé.
    pub droits: bool,
    /// Sa valeur ne se lit qu'avec les droits, et ne l'avait pas été quand le catalogue a été bâti.
    pub a_lire: bool,
}

impl Fiche {
    #[must_use]
    pub fn nouvelle(id: impl Into<String>, nom: impl Into<String>, categorie: Categorie) -> Self {
        Self {
            id: id.into(),
            nom: nom.into(),
            categorie,
            redemarrage: false,
            coche: true,
            cache_si_sans_objet: false,
            droits: false,
            a_lire: false,
        }
    }

    /// Marque le réglage comme demandant les droits administrateur.
    #[must_use]
    pub fn avec_les_droits(mut self) -> Self {
        self.droits = true;
        self
    }
}

pub trait Reglage: Send + Sync {
    fn fiche(&self) -> &Fiche;

    /// Pourquoi le réglage ne s'applique pas à ce PC.
    fn sans_objet(&self, _systeme: &dyn Systeme) -> Option<String> {
        None
    }

    /// # Errors
    /// La valeur actuelle est illisible.
    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur>;

    /// # Errors
    /// La cible ne peut pas être décidée.
    fn cible(&self, systeme: &dyn Systeme) -> Issue<Cible>;

    /// Ce que montre une valeur brute ; `None` si elle n'est pas recevable. Une sauvegarde vient d'un dossier que
    /// tout programme peut écrire : rien n'est appliqué sans passer ici.
    fn decrire(&self, brut: &str) -> Option<String>;

    /// La valeur actuelle vaut-elle la cible ?
    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        actuelle.eq_ignore_ascii_case(cible)
    }

    /// # Errors
    /// Windows refuse, ou la valeur n'est pas recevable.
    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue;
}

/// Un réglage face à ce PC.
pub struct Ligne<'a> {
    pub reglage: &'a dyn Reglage,
    pub actuelle: Option<Valeur>,
    pub cible: Option<Cible>,
    pub sans_objet: Option<String>,
    pub erreur: Option<String>,
}

impl Ligne<'_> {
    #[must_use]
    pub fn a_changer(&self) -> bool {
        match (&self.sans_objet, &self.erreur, &self.actuelle, &self.cible) {
            (None, None, Some(actuelle), Some(cible)) => {
                !self.reglage.atteint(&actuelle.brut, &cible.valeur.brut)
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn resume(&self) -> Resume {
        let fiche = self.reglage.fiche();
        Resume {
            id: fiche.id.clone(),
            nom: fiche.nom.clone(),
            categorie: fiche.categorie,
            redemarrage: fiche.redemarrage,
            coche: fiche.coche,
            actuelle: self.actuelle.as_ref().map(|v| v.affiche.clone()),
            cible: self.cible.as_ref().map(|c| c.valeur.affiche.clone()),
            motif: self.cible.as_ref().map(|c| c.motif.clone()),
            sans_objet: self.sans_objet.clone(),
            erreur: self.erreur.clone(),
            a_changer: self.a_changer(),
            a_lire: fiche.a_lire && self.actuelle.is_none(),
        }
    }
}

/// Une ligne, pour l'interface.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resume {
    pub id: String,
    pub nom: String,
    pub categorie: Categorie,
    pub redemarrage: bool,
    pub coche: bool,
    pub actuelle: Option<String>,
    pub cible: Option<String>,
    pub motif: Option<String>,
    pub sans_objet: Option<String>,
    pub erreur: Option<String>,
    pub a_changer: bool,
    /// Rien n'a pu être lu sans les droits : la page propose de le faire.
    pub a_lire: bool,
}

/// Lit un réglage et sa cible.
#[must_use]
pub fn ligne<'a>(reglage: &'a dyn Reglage, systeme: &dyn Systeme) -> Ligne<'a> {
    let mut ligne = Ligne {
        reglage,
        actuelle: None,
        cible: None,
        sans_objet: reglage.sans_objet(systeme),
        erreur: None,
    };
    if ligne.sans_objet.is_none() {
        match reglage
            .lire(systeme)
            .and_then(|a| Ok((a, reglage.cible(systeme)?)))
        {
            Ok((actuelle, cible)) => {
                ligne.actuelle = Some(actuelle);
                ligne.cible = Some(cible);
            }
            Err(e) => ligne.erreur = Some(format!("Lecture impossible : {e}")),
        }
    }
    ligne
}

/// Tous les réglages face à ce PC, sans ceux qui se cachent faute d'objet.
#[must_use]
pub fn planifier<'a>(reglages: &'a [Box<dyn Reglage>], systeme: &dyn Systeme) -> Vec<Ligne<'a>> {
    reglages
        .iter()
        .map(|r| ligne(r.as_ref(), systeme))
        .filter(|l| !(l.sans_objet.is_some() && l.reglage.fiche().cache_si_sans_objet))
        .collect()
}
