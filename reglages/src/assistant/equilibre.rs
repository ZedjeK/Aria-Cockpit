//! `equilibre.json` : le résultat d'Équilibre, au format de la 0.30. Il débloque Économie et Performance, qui partent
//! de ce réglage et se comparent à la même mesure de départ.

use std::path::Path;

use aria_pc::reglage_gpu::{EtatGpu, Identite};
use serde::{Deserialize, Serialize};

use super::mesure::Statistiques;
use crate::fichiers;

const FICHIER: &str = "equilibre.json";
const TAILLE_MAX: u64 = 256 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Equilibre {
    pub at: String,
    pub gpu_name: String,
    pub gpu_uuid: String,
    pub driver_version: String,
    pub game: Option<String>,
    /// Le réglage de la carte avant l'assistant.
    pub origin: String,
    /// Le réglage retenu, recul de sécurité compris.
    pub result: String,
    /// Un décalage stable a été trouvé (sinon : réglage d'origine plafonné).
    pub found_offset: bool,
    pub baseline: Statistiques,
    pub bench_fps: Option<f64>,
    pub bench_definition: Option<u32>,
    pub result_stats: Option<Statistiques>,
    pub result_fps: Option<f64>,
    /// Le réglage retenu a passé la validation de 15 minutes.
    pub validated: bool,
}

impl Equilibre {
    /// « 10/12 », d'après la date notée ; la date telle quelle si elle n'en est pas une.
    #[must_use]
    pub fn jour(&self) -> String {
        match (self.at.get(5..7), self.at.get(8..10)) {
            (Some(mois), Some(jour)) => format!("{jour}/{mois}"),
            _ => self.at.clone(),
        }
    }

    #[must_use]
    pub fn reglage(&self) -> Option<EtatGpu> {
        EtatGpu::depuis_brut(&self.result)
    }

    /// Par identifiant quand les deux en ont un, par nom sinon.
    #[must_use]
    pub fn va_avec(&self, carte: &Identite) -> bool {
        if !self.gpu_uuid.is_empty() && !carte.uuid.is_empty() {
            self.gpu_uuid.eq_ignore_ascii_case(&carte.uuid)
        } else {
            self.gpu_name.eq_ignore_ascii_case(&carte.nom)
        }
    }

    /// Le pilote a changé depuis : refaire Équilibre est conseillé.
    #[must_use]
    pub fn pilote_change(&self, carte: &Identite) -> bool {
        !self.driver_version.is_empty() && !carte.pilote.is_empty() && self.driver_version != carte.pilote
    }

    /// Le résultat enregistré pour cette carte ; `None` s'il manque, est illisible ou vaut pour une autre.
    #[must_use]
    pub fn charger(donnees: &Path, carte: &Identite) -> Option<Self> {
        let texte = fichiers::lire_borne(donnees, FICHIER, TAILLE_MAX).ok()?;
        let lu: Self = serde_json::from_str(texte.trim_start_matches('\u{feff}')).ok()?;
        (lu.va_avec(carte) && lu.reglage().is_some()).then_some(lu)
    }

    /// # Errors
    /// Écriture impossible.
    pub fn enregistrer(&self, donnees: &Path) -> Result<(), String> {
        let texte = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fichiers::reecrire(donnees, FICHIER, texte.as_bytes()).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANCIEN: &str = r#"{
      "At": "2026-11-18T23:39:27.1+01:00", "GpuName": "RTX d'essai", "GpuUuid": "GPU-essai",
      "DriverVersion": "621.40", "Game": null, "Origin": "p=320000;c=0;o=0;m=0;b=0",
      "Result": "p=320000;c=2685;o=215;m=0;b=0", "FoundOffset": true,
      "Baseline": { "Seconds": 180, "ActiveSeconds": 178, "AvgClock": 2712.4, "ClockP90": 2730, "MaxTemp": 66,
                    "AvgPower": 287.2, "SustainedClock": 2730 },
      "BenchFps": 143.2, "BenchDefinition": 1440, "Validated": true,
      "ResultState": { "PowerLimitMilliwatts": 320000 }
    }"#;

    #[test]
    fn un_resultat_de_la_0_30_se_relit_et_ne_vaut_que_pour_sa_carte() {
        let dossier = tempfile::tempdir().unwrap();
        std::fs::write(dossier.path().join(FICHIER), ANCIEN).unwrap();
        let carte = Identite {
            nom: "RTX d'essai".to_owned(),
            uuid: "GPU-essai".to_owned(),
            pilote: "622.0".to_owned(),
        };
        let lu = Equilibre::charger(dossier.path(), &carte).unwrap();
        assert_eq!(
            lu.reglage().map(|e| (e.plafond_mhz, e.decalage_coeur)),
            Some((2685, 215))
        );
        assert_eq!(
            (lu.baseline.secondes_actives, lu.baseline.frequence_tenue()),
            (178, 2730.0)
        );
        assert!(lu.pilote_change(&carte) && lu.validated && lu.result_stats.is_none());
        let autre = Identite {
            uuid: "GPU-autre".to_owned(),
            ..carte.clone()
        };
        assert!(Equilibre::charger(dossier.path(), &autre).is_none());
        lu.enregistrer(dossier.path()).unwrap();
        assert_eq!(Equilibre::charger(dossier.path(), &carte), Some(lu));
    }
}
