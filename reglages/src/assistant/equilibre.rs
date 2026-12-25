//! `equilibre.json` : le résultat d'Équilibre, au format de la 0.30. Il débloque Économie et Performance, qui partent
//! de ce réglage et se comparent à la même mesure de départ.

use std::path::Path;

use aria_pc::reglage_gpu::{EtatGpu, Identite, ProfilNomme};
use serde::{Deserialize, Serialize};

use super::mesure::Statistiques;
use super::paliers::Objectif;
use super::rapport::nom_du_mode;
use crate::fichiers;

const FICHIER: &str = "equilibre.json";
const TAILLE_MAX: u64 = 256 * 1024;

/// La note d'un profil venu de l'assistant : « Assistant Équilibre · 106,0 FPS au banc (2160p) · validé 15 min ».
#[must_use]
pub fn note_de_profil(objectif: Objectif, fps: Option<f64>, definition: Option<u32>, valide: bool) -> String {
    let mut parts = vec![format!("Assistant {}", nom_du_mode(objectif))];
    if let (Some(f), Some(definition)) = (fps, definition) {
        let images = format!("{f:.1}").replace('.', ",");
        parts.push(format!("{images} FPS au banc ({definition}p)"));
    }
    if valide {
        parts.push("validé 15 min".to_owned());
    }
    parts.join(" · ")
}

/// Le résultat d'Équilibre, prêt à rejoindre « Mes profils ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AEnregistrer {
    pub nom: String,
    pub etat: EtatGpu,
    pub note: String,
}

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

    /// Ce résultat en profil ; `None` s'il est illisible ou si un profil de l'assistant Équilibre le porte déjà.
    #[must_use]
    pub fn a_enregistrer(&self, profils: &[ProfilNomme]) -> Option<AEnregistrer> {
        let etat = self.reglage()?;
        let origine = note_de_profil(Objectif::Equilibre, None, None, false);
        let deja = profils.iter().any(|p| {
            p.note.starts_with(&origine)
                && EtatGpu::depuis_brut(&p.state).is_some_and(|e| e.meme_reglage(&etat))
        });
        if deja {
            return None;
        }
        // « 2026-12-25T20:31:34… » : l'heure n'est ajoutée que si la date se lit.
        let heure = self.at.get(11..16).map(|h| format!(" {h}")).unwrap_or_default();
        // Le fichier n'est pas fiable : un nom trop long serait refusé par la liste des profils.
        let nom = format!("Équilibre du {}{heure}", self.jour())
            .chars()
            .take(60)
            .collect();
        Some(AEnregistrer {
            nom,
            etat,
            note: note_de_profil(
                Objectif::Equilibre,
                self.result_fps,
                self.bench_definition,
                self.validated,
            ),
        })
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

    #[test]
    fn le_resultat_se_propose_en_profil_tant_que_l_assistant_ne_l_a_pas_enregistre() {
        let equilibre = Equilibre {
            at: "2026-12-25T20:31:34.9+01:00".to_owned(),
            result: "p=320000;c=2685;o=100;m=0;b=0".to_owned(),
            bench_definition: Some(2160),
            result_fps: Some(106.0),
            validated: true,
            ..Equilibre::default()
        };
        // Le même réglage enregistré à la main ne dit pas qu'il a été validé : le résultat reste proposé.
        let manuel = ProfilNomme {
            name: "Mon profil".to_owned(),
            state: "p=320000;c=2685;o=100;m=0;b=1".to_owned(),
            note: "Réglage manuel".to_owned(),
            ..ProfilNomme::default()
        };
        let propose = equilibre.a_enregistrer(std::slice::from_ref(&manuel)).unwrap();
        assert_eq!(propose.nom, "Équilibre du 25/12 20:31");
        assert_eq!(
            propose.note,
            "Assistant Équilibre · 106,0 FPS au banc (2160p) · validé 15 min"
        );
        assert_eq!(Some(propose.etat), equilibre.reglage());

        let range = ProfilNomme {
            note: propose.note,
            ..manuel.clone()
        };
        assert!(equilibre.a_enregistrer(std::slice::from_ref(&range)).is_none());
        // Un autre résultat de l'assistant ne compte pas.
        let autre = ProfilNomme {
            state: "p=320000;c=2685;o=85;m=0;b=0".to_owned(),
            ..range
        };
        assert!(equilibre.a_enregistrer(&[manuel, autre]).is_some());
    }

    #[test]
    fn un_resultat_illisible_ou_a_la_date_trafiquee_ne_casse_rien() {
        let illisible = Equilibre {
            result: "n'importe quoi".to_owned(),
            ..Equilibre::default()
        };
        assert!(illisible.a_enregistrer(&[]).is_none());
        let date = Equilibre {
            at: "é".repeat(500),
            result: "p=320000;c=0;o=0;m=0;b=0".to_owned(),
            ..Equilibre::default()
        };
        assert!(date.a_enregistrer(&[]).unwrap().nom.chars().count() <= 60);
    }
}
