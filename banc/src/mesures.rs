//! Les temps de chaque image d'une passe, leur résumé, et le repérage d'une mesure bridée.

use serde::Serialize;

/// Une saccade : une image plus de 2,5 fois plus longue que la normale…
const FACTEUR_SACCADE: f64 = 2.5;
/// … et d'au moins 20 ms.
const SACCADE_MIN_MS: f64 = 20.0;
/// Écart toléré autour d'une limite d'images connue.
const TOLERANCE: f64 = 0.015;

/// Les temps d'image d'une passe, en millisecondes.
#[derive(Debug, Default)]
pub struct Temps(Vec<f64>);

/// Le résumé d'une passe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resume {
    pub images: usize,
    pub secondes: f64,
    pub fps_moyen: f64,
    pub fps_median: f64,
    pub temps_moyen_ms: f64,
    /// Moyenne des 1 % d'images les plus lentes, en images par seconde.
    #[serde(rename = "fps1PourcentBas")]
    pub fps_1_pourcent_bas: f64,
    pub temps_p99_ms: f64,
    pub temps_max_ms: f64,
    pub saccades: usize,
}

fn arrondi(valeur: f64, decimales: i32) -> f64 {
    let echelle = 10_f64.powi(decimales);
    (valeur * echelle).round() / echelle
}

/// Centile par interpolation linéaire sur une liste triée.
fn centile(tries: &[f64], fraction: f64) -> f64 {
    let position = fraction * tries.len().saturating_sub(1) as f64;
    // `as` borne un flottant positif à l'intervalle de l'entier.
    let bas = position.floor() as usize;
    let Some(&valeur_basse) = tries.get(bas) else {
        return 0.0;
    };
    let valeur_haute = tries.get(bas + 1).copied().unwrap_or(valeur_basse);
    valeur_basse + (valeur_haute - valeur_basse) * (position - bas as f64)
}

impl Temps {
    /// Ajoute une image ; une durée nulle ou impossible est ignorée.
    pub fn ajouter(&mut self, ms: f64) {
        if ms.is_finite() && ms > 0.0 {
            self.0.push(ms);
        }
    }

    #[must_use]
    pub fn resumer(&self) -> Resume {
        if self.0.is_empty() {
            return Resume::default();
        }
        let total: f64 = self.0.iter().sum();
        let mut tries = self.0.clone();
        tries.sort_by(f64::total_cmp);
        let nombre = tries.len();
        let pires = ((nombre as f64 * 0.01).ceil() as usize).max(1);
        let moyenne_pires = tries.iter().rev().take(pires).sum::<f64>() / pires as f64;
        let mediane = centile(&tries, 0.5);
        let seuil = (mediane * FACTEUR_SACCADE).max(SACCADE_MIN_MS);
        Resume {
            images: nombre,
            secondes: arrondi(total / 1000.0, 2),
            fps_moyen: arrondi(nombre as f64 * 1000.0 / total, 1),
            fps_median: arrondi(1000.0 / mediane, 1),
            temps_moyen_ms: arrondi(total / nombre as f64, 2),
            fps_1_pourcent_bas: arrondi(1000.0 / moyenne_pires, 1),
            temps_p99_ms: arrondi(centile(&tries, 0.99), 2),
            temps_max_ms: arrondi(tries.last().copied().unwrap_or(0.0), 2),
            saccades: tries.iter().filter(|ms| **ms > seuil).count(),
        }
    }
}

/// Une mesure collée à une limite connue (écran, pilote) ne dit rien des performances de la carte.
#[must_use]
pub fn plafond(fps_median: f64, frequence_ecran: u32, sur_batterie: bool) -> Option<String> {
    if fps_median <= 0.0 {
        return None;
    }
    let ecran = f64::from(frequence_ecran);
    let mut limites = Vec::new();
    if frequence_ecran > 0 {
        limites.push((ecran, "la fréquence de l'écran (V-Sync)"));
        if frequence_ecran >= 60 {
            limites.push((
                ecran - 3.0,
                "la fréquence de l'écran − 3 (limite d'images du pilote, réglée avec G-SYNC)",
            ));
        }
        limites.push((ecran / 2.0, "la moitié de la fréquence de l'écran (V-Sync)"));
    }
    limites.push((60.0, "60 (limite d'images ou écran à 60 Hz)"));
    limites.push((30.0, "30 (limite d'images ou économie d'énergie)"));

    let (limite, raison) = limites
        .into_iter()
        .find(|(limite, _)| (fps_median - limite).abs() / limite <= TOLERANCE)?;
    let mut texte = format!(
        "FPS plafonnés à environ {} : {raison}. La carte n'est pas mesurée à fond.",
        limite.round()
    );
    if sur_batterie {
        texte.push_str(" Le PC est sur batterie : branche-le sur secteur.");
    }
    Some(texte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_resume_donne_moyenne_mediane_et_pires_images() {
        let mut temps = Temps::default();
        for _ in 0..99 {
            temps.ajouter(10.0);
        }
        temps.ajouter(50.0);
        temps.ajouter(0.0);
        temps.ajouter(f64::NAN);
        let resume = temps.resumer();
        assert_eq!(resume.images, 100);
        assert_eq!(resume.fps_median, 100.0);
        assert_eq!(resume.fps_moyen, 96.2);
        assert_eq!(resume.fps_1_pourcent_bas, 20.0);
        assert_eq!(resume.saccades, 1);
        assert_eq!(resume.temps_max_ms, 50.0);
    }

    #[test]
    fn sans_image_le_resume_est_vide() {
        assert_eq!(Temps::default().resumer(), Resume::default());
    }

    #[test]
    fn une_mesure_collee_a_une_limite_est_signalee() {
        assert!(
            plafond(143.9, 144, false)
                .unwrap()
                .contains("fréquence de l'écran")
        );
        assert!(plafond(141.0, 144, false).unwrap().contains("− 3"));
        assert!(plafond(30.1, 144, true).unwrap().contains("batterie"));
        assert!(plafond(231.0, 144, false).is_none());
    }
}
