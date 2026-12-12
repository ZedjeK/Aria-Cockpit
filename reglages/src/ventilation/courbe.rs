//! Les courbes de ventilation et la décision prise à chaque relevé de température. Aucun accès à la carte.
//!
//! Sous le premier point, la courbe rend la main au pilote, qui garde ainsi l'arrêt des ventilateurs au repos ;
//! au-delà du dernier, la vitesse reste la sienne. Les sécurités ne dépendent pas de la courbe : plein régime à partir
//! de 85 °C, et retour au pilote si la température est illisible.

use serde::{Deserialize, Serialize};

pub const POINTS_MIN: usize = 2;
pub const POINTS_MAX: usize = 6;
pub const TEMPERATURE_MIN: u32 = 20;
pub const TEMPERATURE_MAX: u32 = 95;
/// Au-delà, plein régime quelle que soit la courbe.
pub const PLEIN_REGIME: u32 = 85;
/// Écart avant de ralentir ou de rendre la main, pour éviter le va-et-vient.
pub const HYSTERESIS: u32 = 3;
/// Baisse maximale par relevé (un par seconde) : les ventilateurs ralentissent en douceur.
pub const BAISSE_MAX: u32 = 2;

/// À `temperature` °C, les ventilateurs tournent à `vitesse` %.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    #[serde(rename = "TemperatureC", alias = "temperature")]
    pub temperature: u32,
    #[serde(rename = "Percent", alias = "vitesse")]
    pub vitesse: u32,
}

const fn p(temperature: u32, vitesse: u32) -> Point {
    Point { temperature, vitesse }
}

/// Les courbes toutes faites, avec les points de la 0.30.
pub const TOUTES_FAITES: [(&str, [Point; 4]); 3] = [
    ("Calme", [p(50, 30), p(65, 40), p(75, 55), p(83, 80)]),
    ("Équilibré", [p(45, 35), p(60, 50), p(70, 65), p(80, 85)]),
    ("Intensif", [p(40, 45), p(55, 65), p(65, 80), p(75, 100)]),
];

/// Le nom d'une courbe toute faite, tel que la 0.30 le notait.
#[must_use]
pub fn nom_actuel(nom: &str) -> &str {
    match nom {
        "Silencieux" => "Calme",
        "Refroidissement max" => "Intensif",
        autre => autre,
    }
}

/// Pourquoi la courbe est inutilisable.
///
/// # Errors
/// Nombre de points, plages, ordre des températures ou vitesse qui baisse.
pub fn verifier(points: &[Point]) -> Result<(), String> {
    if !(POINTS_MIN..=POINTS_MAX).contains(&points.len()) {
        return Err(format!(
            "La courbe doit avoir de {POINTS_MIN} à {POINTS_MAX} points."
        ));
    }
    if points
        .iter()
        .any(|p| !(TEMPERATURE_MIN..=TEMPERATURE_MAX).contains(&p.temperature))
    {
        return Err(format!(
            "Les températures vont de {TEMPERATURE_MIN} à {TEMPERATURE_MAX} °C."
        ));
    }
    if points.iter().any(|p| p.vitesse > 100) {
        return Err("Les vitesses vont de 0 à 100 %.".to_owned());
    }
    for (a, b) in points.iter().zip(points.iter().skip(1)) {
        if b.temperature <= a.temperature {
            return Err("Chaque point doit être plus chaud que le précédent.".to_owned());
        }
        if b.vitesse < a.vitesse {
            return Err("La vitesse ne peut pas baisser quand la température monte.".to_owned());
        }
    }
    Ok(())
}

/// La vitesse de la courbe à une température, arrondie au pour cent supérieur. `points` est vérifiée.
#[must_use]
pub fn vitesse_a(points: &[Point], temperature: u32) -> u32 {
    let Some(premier) = points.first() else {
        return 100;
    };
    if temperature <= premier.temperature {
        return premier.vitesse;
    }
    for (a, b) in points.iter().zip(points.iter().skip(1)) {
        if temperature <= b.temperature {
            let ecart = b.temperature.saturating_sub(a.temperature).max(1);
            let monte = b.vitesse.saturating_sub(a.vitesse) * temperature.saturating_sub(a.temperature);
            return a.vitesse + monte.div_ceil(ecart);
        }
    }
    points.last().map_or(100, |p| p.vitesse)
}

/// Ce qu'il faut envoyer aux ventilateurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commande {
    /// Rendre la main au pilote.
    Pilote,
    /// Imposer une vitesse, en %.
    Imposer(u32),
}

/// Décide, à chaque relevé, de la commande des ventilateurs.
#[derive(Debug, Clone)]
pub struct Controleur {
    points: Vec<Point>,
    min: u32,
    max: u32,
    /// La vitesse imposée ; `None` tant que le pilote a la main.
    imposee: Option<u32>,
}

impl Controleur {
    /// `min` et `max` : la plage de vitesses que la carte accepte.
    ///
    /// # Errors
    /// Courbe inutilisable ou plage incohérente.
    pub fn nouveau(points: &[Point], min: u32, max: u32) -> Result<Self, String> {
        verifier(points)?;
        if min > max || max > 100 {
            return Err("La plage des ventilateurs de la carte est incohérente.".to_owned());
        }
        Ok(Self {
            points: points.to_vec(),
            min,
            max,
            imposee: None,
        })
    }

    #[must_use]
    pub fn imposee(&self) -> Option<u32> {
        self.imposee
    }

    /// La commande pour ce relevé ; `None` si rien ne change.
    pub fn suivant(&mut self, temperature: Option<u32>) -> Option<Commande> {
        // Température illisible : le pilote, lui, la voit toujours.
        let Some(t) = temperature else {
            return self.rendre();
        };
        if t >= PLEIN_REGIME {
            return self.imposer(self.max);
        }
        let seuil = self.points.first().map_or(TEMPERATURE_MAX, |p| p.temperature);
        let Some(actuelle) = self.imposee else {
            return (t >= seuil).then(|| self.voulue(t)).and_then(|v| self.imposer(v));
        };
        if t + HYSTERESIS < seuil {
            return self.rendre();
        }
        let mut cible = self.voulue(t);
        if cible < actuelle {
            // Ralentir seulement si la courbe le demande encore quelques degrés plus haut, et par petits pas.
            let plancher = self.voulue(t + HYSTERESIS);
            if plancher >= actuelle {
                return None;
            }
            cible = plancher.max(actuelle.saturating_sub(BAISSE_MAX));
        }
        self.imposer(cible)
    }

    fn voulue(&self, temperature: u32) -> u32 {
        vitesse_a(&self.points, temperature).clamp(self.min, self.max)
    }

    fn imposer(&mut self, vitesse: u32) -> Option<Commande> {
        if self.imposee == Some(vitesse) {
            return None;
        }
        self.imposee = Some(vitesse);
        Some(Commande::Imposer(vitesse))
    }

    fn rendre(&mut self) -> Option<Commande> {
        self.imposee.take().map(|_| Commande::Pilote)
    }

    /// Oublie la vitesse imposée : les ventilateurs ont été rendus au pilote, par une erreur ou à l'arrêt.
    pub fn remettre(&mut self) {
        self.imposee = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESSAI: [Point; 3] = [p(50, 40), p(70, 60), p(80, 90)];

    fn controleur(min: u32, max: u32) -> Controleur {
        Controleur::nouveau(&ESSAI, min, max).unwrap()
    }

    #[test]
    fn les_courbes_toutes_faites_sont_valides_et_de_plus_en_plus_fortes() {
        for (_, points) in TOUTES_FAITES {
            verifier(&points).unwrap();
        }
        let a_70: Vec<u32> = TOUTES_FAITES.iter().map(|(_, c)| vitesse_a(c, 70)).collect();
        assert!(a_70.windows(2).all(|w| w[0] < w[1]), "{a_70:?}");
        assert_eq!(nom_actuel("Refroidissement max"), "Intensif");
    }

    #[test]
    fn les_courbes_incoherentes_sont_refusees() {
        let mauvaises: [&[Point]; 6] = [
            &[p(50, 40)],
            &[p(50, 40), p(50, 60)],
            &[p(50, 60), p(70, 40)],
            &[p(10, 40), p(70, 60)],
            &[p(50, 40), p(99, 60)],
            &[p(50, 40), p(70, 120)],
        ];
        for points in mauvaises {
            assert!(verifier(points).is_err(), "{points:?}");
            assert!(Controleur::nouveau(points, 30, 100).is_err());
        }
    }

    #[test]
    fn la_vitesse_s_interpole_entre_les_points() {
        let attendues = [(40, 40), (50, 40), (60, 50), (75, 75), (71, 63), (95, 90)];
        for (t, v) in attendues {
            assert_eq!(vitesse_a(&ESSAI, t), v, "à {t} °C");
        }
    }

    #[test]
    fn le_pilote_garde_la_main_sous_le_premier_point_puis_la_courbe_la_prend() {
        let mut c = controleur(45, 100);
        assert_eq!((c.suivant(Some(35)), c.suivant(Some(49))), (None, None));
        // 40 % demandés, 45 % au minimum pour la carte.
        assert_eq!(c.suivant(Some(50)), Some(Commande::Imposer(45)));
        assert_eq!(c.suivant(Some(60)), Some(Commande::Imposer(50)));
        assert_eq!(c.suivant(Some(60)), None);
    }

    #[test]
    fn plein_regime_au_dela_du_seuil_quelle_que_soit_la_courbe() {
        let mut c = Controleur::nouveau(&TOUTES_FAITES[0].1, 30, 95).unwrap();
        assert_eq!(c.suivant(Some(PLEIN_REGIME)), Some(Commande::Imposer(95)));
        assert_eq!(c.suivant(Some(90)), None);
    }

    #[test]
    fn une_temperature_illisible_rend_la_main_au_pilote() {
        let mut c = controleur(30, 100);
        c.suivant(Some(70));
        assert_eq!(c.suivant(None), Some(Commande::Pilote));
        assert_eq!((c.imposee(), c.suivant(None)), (None, None));
    }

    #[test]
    fn la_vitesse_monte_d_un_coup_et_descend_doucement() {
        let mut c = controleur(30, 100);
        c.suivant(Some(60));
        assert_eq!(c.suivant(Some(75)), Some(Commande::Imposer(75)));
        assert_eq!(c.suivant(Some(73)), None);
        assert_eq!(c.suivant(Some(65)), Some(Commande::Imposer(73)));
        assert_eq!(c.suivant(Some(65)), Some(Commande::Imposer(71)));
    }

    #[test]
    fn le_pilote_ne_reprend_que_bien_sous_le_premier_point() {
        let mut c = controleur(30, 100);
        c.suivant(Some(55));
        assert_ne!(c.suivant(Some(48)), Some(Commande::Pilote));
        assert_eq!(c.suivant(Some(46)), Some(Commande::Pilote));
        assert_eq!(c.imposee(), None);
    }
}
