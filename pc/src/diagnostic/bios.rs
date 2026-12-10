//! Où trouver chaque option dans le BIOS, selon la marque de la carte mère (`config/bios`). Un dossier `bios` à côté
//! de l'exe remplace un fichier sans recompiler. L'appli explique ces réglages sans les écrire ; le seul du BIOS qu'elle
//! écrit, la limite de charge Dell et HP, passe par `crate::charge`.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;

use serde::Deserialize;

const INTEGRES: [(&str, &str); 5] = [
    ("asrock.json", include_str!("../../../config/bios/asrock.json")),
    ("asus.json", include_str!("../../../config/bios/asus.json")),
    ("generic.json", include_str!("../../../config/bios/generic.json")),
    (
        "gigabyte.json",
        include_str!("../../../config/bios/gigabyte.json"),
    ),
    ("msi.json", include_str!("../../../config/bios/msi.json")),
];
/// Un fichier de remplacement plus gros n'est pas un guide.
const TAILLE_MAX: u64 = 64 * 1024;

#[derive(Debug, Clone, Default, Deserialize)]
struct Choix {
    path: String,
    value: String,
    #[serde(default)]
    alternates: Vec<String>,
}

/// Le guide d'une marque.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marque {
    #[serde(rename = "brand")]
    pub nom: String,
    #[serde(rename = "match", default)]
    reconnaissance: Vec<String>,
    /// La touche qui ouvre le BIOS au démarrage.
    pub setup_key: String,
    pub advanced_mode_key: Option<String>,
    /// L'outil de mise à jour du BIOS.
    pub update_tool: String,
    #[serde(default)]
    options: BTreeMap<String, Choix>,
}

/// Le guide retenu pour la carte mère, complété par le guide générique.
#[derive(Debug, Clone, Default)]
pub struct Guide {
    pub marque: Marque,
    generique: Marque,
}

/// Les fichiers du dossier `bios` posé à côté de l'exe.
fn remplacements() -> Vec<(String, String)> {
    let Some(dossier) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("bios")))
    else {
        return Vec::new();
    };
    let Ok(entrees) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    entrees
        .filter_map(Result::ok)
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .filter_map(|entree| {
            let mut texte = String::new();
            fs::File::open(entree.path())
                .ok()?
                .take(TAILLE_MAX)
                .read_to_string(&mut texte)
                .ok()?;
            Some((entree.file_name().to_string_lossy().to_ascii_lowercase(), texte))
        })
        .collect()
}

impl Guide {
    /// Le guide de la marque de cette carte mère ; un fichier illisible est signalé dans `avis`.
    #[must_use]
    pub fn pour(fabricant: &str, avis: &mut Vec<String>) -> Self {
        let mut fichiers: BTreeMap<String, String> = INTEGRES
            .iter()
            .map(|(nom, texte)| ((*nom).to_owned(), (*texte).to_owned()))
            .collect();
        fichiers.extend(remplacements());
        let marques: Vec<Marque> = fichiers
            .iter()
            .filter_map(|(nom, texte)| {
                serde_json::from_str(texte.trim_start_matches('\u{feff}'))
                    .map_err(|e| avis.push(format!("Fichier BIOS {nom} illisible : {e}")))
                    .ok()
            })
            .collect();
        let generique = marques
            .iter()
            .find(|m| m.reconnaissance.is_empty())
            .cloned()
            .unwrap_or_default();
        let fabricant = fabricant.to_lowercase();
        let marque = marques
            .into_iter()
            .find(|m| {
                m.reconnaissance
                    .iter()
                    .any(|r| fabricant.contains(&r.to_lowercase()))
            })
            .unwrap_or_else(|| generique.clone());
        Self { marque, generique }
    }

    /// La marque est-elle inconnue ?
    #[must_use]
    pub fn est_generique(&self) -> bool {
        self.marque.reconnaissance.is_empty()
    }

    /// Le chemin d'une option, puis ses autres noms.
    #[must_use]
    pub fn etapes(&self, option: &str) -> Vec<String> {
        let Some(choix) = self
            .marque
            .options
            .get(option)
            .or_else(|| self.generique.options.get(option))
        else {
            return Vec::new();
        };
        let mut etapes = vec![format!("{} → {}", choix.path, choix.value)];
        if !choix.alternates.is_empty() {
            etapes.push(format!("Autres noms possibles : {}", choix.alternates.join(", ")));
        }
        etapes
    }

    /// Comment entrer dans le BIOS de cette carte mère.
    #[must_use]
    pub fn acces(&self, fabricant: &str) -> String {
        let nom = if self.est_generique() {
            fabricant
        } else {
            &self.marque.nom
        };
        let avance = self
            .marque
            .advanced_mode_key
            .as_ref()
            .map(|t| format!(", puis {t} pour le mode avancé"))
            .unwrap_or_default();
        format!(
            "Carte mère {nom} : touche {} au démarrage{avance}.",
            self.marque.setup_key
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_marque_se_reconnait_a_son_fabricant() {
        let mut avis = Vec::new();
        let msi = Guide::pour("Micro-Star International Co., Ltd.", &mut avis);
        assert_eq!(msi.marque.nom, "MSI");
        assert!(msi.etapes("rebar")[0].contains("Re-Size BAR"));
        assert!(msi.acces("x").contains("touche Suppr au démarrage, puis F7"));
        assert!(avis.is_empty(), "{avis:?}");
    }

    #[test]
    fn une_marque_inconnue_prend_le_guide_generique() {
        let guide = Guide::pour("Fabricant inconnu", &mut Vec::new());
        assert!(guide.est_generique());
        assert!(!guide.etapes("secure_boot").is_empty());
        assert!(guide.etapes("option.absente").is_empty());
        assert!(guide.acces("Biostar").starts_with("Carte mère Biostar"));
    }

    #[test]
    fn chaque_guide_integre_se_lit_et_couvre_les_options_du_diagnostic() {
        for (nom, texte) in INTEGRES {
            let marque: Marque = serde_json::from_str(texte).unwrap_or_else(|e| panic!("{nom} : {e}"));
            for option in ["csm", "above_4g", "rebar", "secure_boot", "tpm.intel", "tpm.amd"] {
                assert!(marque.options.contains_key(option), "{nom} : {option}");
            }
        }
    }
}
