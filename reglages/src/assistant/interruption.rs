//! Un assistant interrompu (appli quittée, plantage, session fermée) laisse la carte sur un palier d'essai et a retiré
//! le réglage gardé au démarrage. Une marque posée avant la première écriture permet de proposer, au lancement suivant,
//! de remettre le réglage d'avant. Rien n'est remis sans réponse.

use std::path::Path;

use aria_pc::reglage_gpu::{EtatGpu, Identite, Limites};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::fichiers;

const FICHIER: &str = "assistant-en-cours.json";
const TAILLE_MAX: u64 = 16 * 1024;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Marque {
    at: String,
    gpu_uuid: String,
    gpu_name: String,
    before: String,
}

/// Ce qu'un assistant interrompu permet de remettre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interruption {
    /// Quand l'assistant a commencé.
    pub le: Option<OffsetDateTime>,
    pub avant: EtatGpu,
}

/// Note le réglage d'avant, avant que l'assistant touche à la carte.
///
/// # Errors
/// La marque ne s'écrit pas.
pub fn marquer(
    donnees: &Path,
    carte: &Identite,
    avant: &EtatGpu,
    quand: OffsetDateTime,
) -> Result<(), String> {
    let marque = Marque {
        at: quand.format(&Rfc3339).map_err(|e| e.to_string())?,
        gpu_uuid: carte.uuid.clone(),
        gpu_name: carte.nom.clone(),
        before: avant.brut(),
    };
    let texte = serde_json::to_string_pretty(&marque).map_err(|e| e.to_string())?;
    fichiers::reecrire(donnees, FICHIER, texte.as_bytes()).map(|_| ())
}

/// L'assistant est allé au bout, ou la personne a repris la main.
pub fn effacer(donnees: &Path) {
    // Une marque qui ne s'efface pas sera reproposée : rien n'est appliqué sans réponse.
    let _ = fichiers::effacer(donnees, FICHIER);
}

/// Ce qu'il y a à proposer pour cette carte, face à ce qu'elle porte (`actuel`). Une marque devenue sans objet est
/// effacée. Le fichier est modifiable sans droits : son réglage passe par les bornes prudentes.
#[must_use]
pub fn a_proposer(
    donnees: &Path,
    carte: &Identite,
    limites: &Limites,
    actuel: &EtatGpu,
) -> Option<Interruption> {
    let texte = fichiers::lire_borne(donnees, FICHIER, TAILLE_MAX).ok()?;
    let marque: Marque = serde_json::from_str(&texte).unwrap_or_default();
    // Marque d'une autre carte : gardée, au cas où elle revienne.
    if !marque.gpu_uuid.is_empty()
        && !carte.uuid.is_empty()
        && !marque.gpu_uuid.eq_ignore_ascii_case(&carte.uuid)
    {
        return None;
    }
    let avant = EtatGpu::depuis_brut(&marque.before).filter(|a| limites.permet(a).is_ok());
    let a_remettre = avant.filter(|a| !a.meme_reglage(actuel) || (a.au_demarrage && !actuel.au_demarrage));
    match a_remettre {
        Some(avant) => Some(Interruption {
            le: OffsetDateTime::parse(&marque.at, &Rfc3339).ok(),
            avant,
        }),
        None => {
            effacer(donnees);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn carte() -> Identite {
        Identite {
            nom: "RTX d'essai".to_owned(),
            uuid: "GPU-essai".to_owned(),
            pilote: "621.40".to_owned(),
        }
    }

    fn limites() -> Limites {
        Limites {
            puissance_min_mw: 150_000,
            puissance_max_mw: 370_000,
            puissance_usine_mw: 320_000,
            frequence_min: 210,
            frequence_max: 3105,
            coeur_min: -300,
            coeur_max: 300,
            memoire_min: -500,
            memoire_max: 1500,
            plafond_possible: true,
            puissance_reglable: true,
        }
    }

    fn usine() -> EtatGpu {
        EtatGpu {
            puissance_mw: 320_000,
            ..EtatGpu::default()
        }
    }

    fn marque(avant: &EtatGpu) -> tempfile::TempDir {
        let dossier = tempfile::tempdir().unwrap();
        marquer(dossier.path(), &carte(), avant, datetime!(2026-12-11 21:00 +1)).unwrap();
        dossier
    }

    #[test]
    fn un_palier_reste_sur_la_carte_se_propose_jusqu_a_la_reponse() {
        let avant = EtatGpu {
            decalage_coeur: 150,
            au_demarrage: true,
            ..usine()
        };
        let dossier = marque(&avant);
        let palier = EtatGpu {
            decalage_coeur: 230,
            ..usine()
        };
        for _ in 0..2 {
            let vu = a_proposer(dossier.path(), &carte(), &limites(), &palier).unwrap();
            assert_eq!(vu.avant, avant);
            assert_eq!(vu.le, Some(datetime!(2026-12-11 21:00 +1)));
        }
        effacer(dossier.path());
        assert_eq!(a_proposer(dossier.path(), &carte(), &limites(), &palier), None);
    }

    #[test]
    fn le_reglage_perdu_au_demarrage_se_propose_meme_a_valeurs_egales() {
        let avant = EtatGpu {
            au_demarrage: true,
            ..usine()
        };
        let dossier = marque(&avant);
        assert!(a_proposer(dossier.path(), &carte(), &limites(), &usine()).is_some());
    }

    #[test]
    fn une_marque_sans_objet_ou_retouchee_s_efface_sans_rien_proposer() {
        let hors_bornes = EtatGpu {
            decalage_coeur: 900,
            ..usine()
        };
        for avant in [usine(), hors_bornes] {
            let dossier = marque(&avant);
            assert_eq!(a_proposer(dossier.path(), &carte(), &limites(), &usine()), None);
            assert!(!dossier.path().join(FICHIER).exists());
        }
        let dossier = tempfile::tempdir().unwrap();
        std::fs::write(dossier.path().join(FICHIER), "{pas du json").unwrap();
        assert_eq!(a_proposer(dossier.path(), &carte(), &limites(), &usine()), None);
        assert!(!dossier.path().join(FICHIER).exists());
    }

    #[test]
    fn la_marque_d_une_autre_carte_est_gardee_sans_etre_proposee() {
        let dossier = marque(&EtatGpu {
            decalage_coeur: 150,
            ..usine()
        });
        let autre = Identite {
            uuid: "GPU-autre".to_owned(),
            ..carte()
        };
        assert_eq!(a_proposer(dossier.path(), &autre, &limites(), &usine()), None);
        assert!(dossier.path().join(FICHIER).exists());
    }
}
