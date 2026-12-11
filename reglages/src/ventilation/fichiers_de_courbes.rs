//! Les courbes gardées, aux formats de la 0.30 : la courbe choisie (`ventilateur.json`) et les courbes enregistrées
//! (`ventilateur-profils.json`). Les deux sont modifiables sans droits : tout ce qui en vient est revérifié.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::courbe::{Point, nom_actuel, verifier};
use crate::fichiers;

const CHOIX: &str = "ventilateur.json";
const PROFILS: &str = "ventilateur-profils.json";
const TAILLE_MAX: u64 = 256 * 1024;
const PROFILS_MAX: usize = 50;
const NOM_MAX: usize = 60;

/// La courbe choisie, et si elle tourne.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Choix {
    pub name: String,
    pub points: Vec<Point>,
    /// Vrai tant que la courbe pilote les ventilateurs. Encore vrai au lancement : elle ne s'est pas arrêtée
    /// proprement.
    pub active: bool,
    /// À relancer au prochain lancement ; faux dès que la personne rend la main au pilote.
    pub resume: bool,
}

/// Une courbe enregistrée sous un nom, valable pour toutes les cartes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Profil {
    pub name: String,
    pub points: Vec<Point>,
    pub at: String,
}

fn lire(donnees: &Path, nom: &str) -> Option<String> {
    let texte = fichiers::lire_borne(donnees, nom, TAILLE_MAX).ok()?;
    Some(texte.trim_start_matches('\u{feff}').to_owned())
}

fn ecrire(donnees: &Path, nom: &str, valeur: &impl Serialize) -> Result<(), String> {
    let texte = serde_json::to_string_pretty(valeur).map_err(|e| e.to_string())?;
    fichiers::reecrire(donnees, nom, texte.as_bytes()).map(|_| ())
}

/// Un nom de courbe : de 1 à 60 caractères, sans caractère de contrôle.
#[must_use]
pub fn nom_valide(nom: &str) -> bool {
    let nom = nom.trim();
    !nom.is_empty() && nom.chars().count() <= NOM_MAX && !nom.chars().any(char::is_control)
}

fn meme_nom(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Choix {
    /// La courbe choisie ; `None` s'il n'y en a pas ou si le fichier est incohérent.
    #[must_use]
    pub fn charger(donnees: &Path) -> Option<Self> {
        let mut choix: Self = serde_json::from_str(&lire(donnees, CHOIX)?).ok()?;
        if !nom_valide(&choix.name) || verifier(&choix.points).is_err() {
            return None;
        }
        choix.name = nom_actuel(&choix.name).to_owned();
        Some(choix)
    }

    /// # Errors
    /// Écriture impossible.
    pub fn enregistrer(&self, donnees: &Path) -> Result<(), String> {
        ecrire(donnees, CHOIX, self)
    }

    /// La courbe ne tourne plus ; `par_la_personne` : elle ne sera pas relancée d'elle-même.
    ///
    /// # Errors
    /// Écriture impossible.
    pub fn noter_l_arret(donnees: &Path, par_la_personne: bool) -> Result<(), String> {
        match Self::charger(donnees) {
            Some(choix) => Self {
                active: false,
                resume: choix.resume && !par_la_personne,
                ..choix
            }
            .enregistrer(donnees),
            None => Ok(()),
        }
    }
}

/// Les courbes enregistrées lisibles et cohérentes, de la plus récente à la plus ancienne : une courbe abîmée est
/// ignorée, pas les autres.
#[must_use]
pub fn profils(donnees: &Path) -> Vec<Profil> {
    let lus: Vec<serde_json::Value> = lire(donnees, PROFILS)
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut profils: Vec<Profil> = lus
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Profil>(v).ok())
        .filter(|p| nom_valide(&p.name) && verifier(&p.points).is_ok())
        .take(PROFILS_MAX)
        .collect();
    profils.sort_by(|a, b| b.at.cmp(&a.at));
    profils
}

/// Enregistre une courbe, en remplaçant celle de même nom.
///
/// # Errors
/// Nom ou courbe refusés, trop de courbes, ou écriture impossible.
pub fn enregistrer_profil(donnees: &Path, nom: &str, points: &[Point], le: String) -> Result<(), String> {
    if !nom_valide(nom) {
        return Err(format!("Donne un nom de 1 à {NOM_MAX} caractères."));
    }
    verifier(points)?;
    let mut tous = profils(donnees);
    tous.retain(|p| !meme_nom(&p.name, nom));
    if tous.len() >= PROFILS_MAX {
        return Err("Trop de courbes : supprimes-en avant d'en ajouter.".to_owned());
    }
    tous.push(Profil {
        name: nom.trim().to_owned(),
        points: points.to_vec(),
        at: le,
    });
    ecrire(donnees, PROFILS, &tous)
}

/// # Errors
/// Écriture impossible.
pub fn supprimer_profil(donnees: &Path, nom: &str) -> Result<(), String> {
    let mut tous = profils(donnees);
    tous.retain(|p| !meme_nom(&p.name, nom));
    ecrire(donnees, PROFILS, &tous)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANCIEN: &str = r#"{ "Name": "Silencieux", "Active": true, "Resume": true, "Points": [
        { "TemperatureC": 50, "Percent": 30 }, { "TemperatureC": 65, "Percent": 40 } ] }"#;

    fn points() -> Vec<Point> {
        vec![
            Point {
                temperature: 45,
                vitesse: 35,
            },
            Point {
                temperature: 70,
                vitesse: 70,
            },
        ]
    }

    #[test]
    fn la_courbe_de_la_0_30_se_relit_et_son_arret_se_note() {
        let dossier = tempfile::tempdir().unwrap();
        std::fs::write(dossier.path().join(CHOIX), ANCIEN).unwrap();
        let lue = Choix::charger(dossier.path()).unwrap();
        assert_eq!((lue.name.as_str(), lue.active, lue.resume), ("Calme", true, true));
        Choix::noter_l_arret(dossier.path(), false).unwrap();
        let apres = Choix::charger(dossier.path()).unwrap();
        assert_eq!((apres.active, apres.resume), (false, true));
        Choix::noter_l_arret(dossier.path(), true).unwrap();
        assert!(!Choix::charger(dossier.path()).unwrap().resume);
    }

    #[test]
    fn un_fichier_abime_ou_incoherent_est_ignore() {
        let dossier = tempfile::tempdir().unwrap();
        for texte in [
            "pas du json",
            r#"{"Name":"Faux","Points":[{"TemperatureC":70,"Percent":50},{"TemperatureC":60,"Percent":60}]}"#,
            r#"{"Name":"Vide","Active":true}"#,
        ] {
            std::fs::write(dossier.path().join(CHOIX), texte).unwrap();
            assert_eq!(Choix::charger(dossier.path()), None, "{texte}");
        }
    }

    #[test]
    fn un_meme_nom_remplace_et_une_courbe_abimee_n_emporte_pas_les_autres() {
        let dossier = tempfile::tempdir().unwrap();
        std::fs::write(
            dossier.path().join(PROFILS),
            r#"[ {"Name":"Nuit","At":"2026-11-01T20:00:00","Points":[{"TemperatureC":45,"Percent":35},{"TemperatureC":70,"Percent":70}]},
                 {"Name":"Fausse","Points":[{"TemperatureC":70,"Percent":70}]}, 12 ]"#,
        )
        .unwrap();
        assert_eq!(profils(dossier.path()).len(), 1);
        enregistrer_profil(
            dossier.path(),
            " nuit ",
            &points(),
            "2026-12-11T14:00:00".to_owned(),
        )
        .unwrap();
        enregistrer_profil(dossier.path(), "Jeu", &points(), "2026-12-11T15:00:00".to_owned()).unwrap();
        let noms: Vec<String> = profils(dossier.path()).into_iter().map(|p| p.name).collect();
        assert_eq!(noms, ["Jeu", "nuit"]);
        supprimer_profil(dossier.path(), "NUIT").unwrap();
        assert_eq!(profils(dossier.path()).len(), 1);
        assert!(enregistrer_profil(dossier.path(), "  ", &points(), String::new()).is_err());
    }
}
