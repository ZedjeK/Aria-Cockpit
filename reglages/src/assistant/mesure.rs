//! Ce qu'une mesure dit d'un palier : des moyennes sur les seules secondes où la carte travaillait. Les noms gardés
//! sur le disque sont ceux de la 0.30 (`equilibre.json`).

use aria_pc::telemetrie::Releve;
use serde::{Deserialize, Serialize};

/// Charge à partir de laquelle une seconde compte.
pub const CHARGE_ACTIVE: u32 = 30;
/// Secondes de travail minimum pour juger.
pub const ACTIF_MIN: u32 = 30;

/// Les raisons de bridage de NVML (`nvmlClocksEventReasons`).
pub const BRIDEE_PAR_LA_PUISSANCE: u64 = 0x4;
const BRIDEE_PAR_LA_CHALEUR: u64 = 0x20 | 0x40;
/// Frein d'urgence : fréquence divisée par deux ou plus.
const FREIN_D_URGENCE: u64 = 0x8 | 0x80;

/// Une seconde de la carte.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Echantillon {
    pub charge: Option<u32>,
    pub temperature: Option<u32>,
    pub frequence: Option<u32>,
    pub puissance_w: Option<f64>,
    pub limite_w: Option<f64>,
    pub memoire_utilisee: Option<u64>,
    pub memoire_totale: Option<u64>,
    pub ventilateur: Option<u32>,
    pub bridage: Option<u64>,
}

impl Echantillon {
    /// Un relevé de la carte, avec ses raisons de bridage.
    #[must_use]
    pub fn de((releve, bridage): (Releve, Option<u64>)) -> Self {
        let watts = |mw: Option<u32>| mw.map(|v| f64::from(v) / 1000.0);
        Self {
            charge: releve.charge,
            temperature: releve.temperature,
            frequence: releve.frequence,
            puissance_w: watts(releve.puissance_mw),
            limite_w: watts(releve.limite_mw),
            memoire_utilisee: releve.memoire_utilisee,
            memoire_totale: releve.memoire_totale,
            ventilateur: releve.ventilateur,
            bridage,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Statistiques {
    #[serde(rename = "Seconds")]
    pub secondes: u32,
    #[serde(rename = "ActiveSeconds")]
    pub secondes_actives: u32,
    #[serde(rename = "AvgLoad")]
    pub charge_moyenne: f64,
    #[serde(rename = "AvgTemp")]
    pub temperature_moyenne: f64,
    #[serde(rename = "MaxTemp")]
    pub temperature_max: u32,
    #[serde(rename = "AvgClock")]
    pub frequence_moyenne: f64,
    #[serde(rename = "MaxClock")]
    pub frequence_max: u32,
    #[serde(rename = "AvgPower")]
    pub puissance_moyenne: Option<f64>,
    #[serde(rename = "PowerLimit")]
    pub limite_de_puissance: Option<f64>,
    #[serde(rename = "MaxVramBytes")]
    pub memoire_max: Option<u64>,
    #[serde(rename = "MaxVramRatio")]
    pub memoire_max_part: Option<f64>,
    #[serde(rename = "MaxFan")]
    pub ventilateur_max: Option<u32>,
    #[serde(rename = "PowerCapShare")]
    pub part_bridee_puissance: f64,
    #[serde(rename = "ThermalShare")]
    pub part_bridee_chaleur: f64,
    #[serde(rename = "EmergencyShare")]
    pub part_frein_d_urgence: f64,
    #[serde(rename = "ClockP90")]
    pub frequence_p90: f64,
}

impl Statistiques {
    /// La fréquence haute tenue régulièrement (90e centile, à défaut la moyenne).
    #[must_use]
    pub fn frequence_tenue(&self) -> f64 {
        if self.frequence_p90 > 0.0 {
            self.frequence_p90
        } else {
            self.frequence_moyenne
        }
    }

    /// La carte a assez travaillé pour qu'on juge.
    #[must_use]
    pub fn concluante(&self) -> bool {
        self.secondes_actives >= ACTIF_MIN
    }

    /// Résume une mesure à un échantillon par seconde. La charge seule dit si la carte travaille : avec un plafond et un
    /// décalage, NVML peut annoncer « au repos » en pleine charge.
    #[must_use]
    pub fn de(echantillons: &[Echantillon]) -> Self {
        let actifs: Vec<&Echantillon> = echantillons
            .iter()
            .filter(|e| e.charge.is_some_and(|c| c >= CHARGE_ACTIVE))
            .collect();
        let moyenne = |valeurs: Vec<f64>| {
            (!valeurs.is_empty()).then(|| valeurs.iter().sum::<f64>() / valeurs.len() as f64)
        };
        let part = |raison: u64| {
            if actifs.is_empty() {
                0.0
            } else {
                actifs
                    .iter()
                    .filter(|e| e.bridage.is_some_and(|b| b & raison != 0))
                    .count() as f64
                    / actifs.len() as f64
            }
        };
        let temperatures: Vec<u32> = actifs.iter().filter_map(|e| e.temperature).collect();
        let mut frequences: Vec<u32> = actifs.iter().filter_map(|e| e.frequence).collect();
        frequences.sort_unstable();
        let memoire = actifs
            .iter()
            .filter_map(|e| e.memoire_utilisee.zip(e.memoire_totale.filter(|t| *t > 0)))
            .max_by_key(|(utilisee, _)| *utilisee);
        // Centile par rang le plus proche.
        let rang = (frequences.len() * 9).div_ceil(10).saturating_sub(1);
        Self {
            secondes: u32::try_from(echantillons.len()).unwrap_or(u32::MAX),
            secondes_actives: u32::try_from(actifs.len()).unwrap_or(u32::MAX),
            charge_moyenne: moyenne(actifs.iter().filter_map(|e| e.charge.map(f64::from)).collect())
                .unwrap_or(0.0),
            temperature_moyenne: moyenne(temperatures.iter().copied().map(f64::from).collect())
                .unwrap_or(0.0),
            temperature_max: temperatures.iter().copied().max().unwrap_or(0),
            frequence_moyenne: moyenne(frequences.iter().copied().map(f64::from).collect()).unwrap_or(0.0),
            frequence_max: frequences.last().copied().unwrap_or(0),
            puissance_moyenne: moyenne(actifs.iter().filter_map(|e| e.puissance_w).collect()),
            limite_de_puissance: actifs.iter().filter_map(|e| e.limite_w).next_back(),
            memoire_max: memoire.map(|(utilisee, _)| utilisee),
            memoire_max_part: memoire.map(|(utilisee, totale)| utilisee as f64 / totale as f64),
            ventilateur_max: actifs.iter().filter_map(|e| e.ventilateur).max(),
            part_bridee_puissance: part(BRIDEE_PAR_LA_PUISSANCE),
            part_bridee_chaleur: part(BRIDEE_PAR_LA_CHALEUR),
            part_frein_d_urgence: part(FREIN_D_URGENCE),
            frequence_p90: frequences.get(rang).copied().map_or(0.0, f64::from),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_secondes_de_travail_comptent() {
        let seconde = |charge, frequence, bridage| Echantillon {
            charge: Some(charge),
            frequence: Some(frequence),
            puissance_w: Some(f64::from(frequence) / 10.0),
            bridage: Some(bridage),
            ..Echantillon::default()
        };
        let mut mesure: Vec<Echantillon> = (1..=10).map(|i| seconde(99, 2700 + i * 10, 0x4)).collect();
        mesure.push(seconde(5, 210, 0x1));
        let vue = Statistiques::de(&mesure);
        assert_eq!((vue.secondes, vue.secondes_actives), (11, 10));
        assert_eq!((vue.frequence_max, vue.frequence_p90), (2800, 2790.0));
        assert!((vue.part_bridee_puissance - 1.0).abs() < f64::EPSILON);
        assert!(!vue.concluante());
        assert_eq!(Statistiques::de(&[]), Statistiques::default());
    }
}
