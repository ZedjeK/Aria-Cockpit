//! Les cartes GeForce connues (`config/gpus/geforce.json`) : seulement ce qui est fixe pour un modèle (architecture,
//! mémoire, RTX). Les fréquences et puissances se lisent sur la carte.

use serde::Deserialize;

const TABLE: &str = include_str!("../../config/gpus/geforce.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Modele {
    #[serde(rename = "name")]
    pub nom: String,
    pub arch: String,
    pub segment: String,
    #[serde(rename = "memory", default)]
    pub memoire: Vec<String>,
    #[serde(default)]
    pub rtx: bool,
}

#[derive(Deserialize)]
struct Document {
    models: Vec<Modele>,
}

impl Modele {
    /// L'architecture et les générations de cartes qu'elle couvre.
    #[must_use]
    pub fn architecture(&self) -> &str {
        match self.arch.as_str() {
            "Kepler" => "Kepler (GTX 600 et 700)",
            "Maxwell" => "Maxwell (GTX 750 et 900)",
            "Pascal" => "Pascal (GTX 10)",
            "Turing" => "Turing (GTX 16 et RTX 20)",
            "Ampere" => "Ampere (RTX 30)",
            "Ada" => "Ada Lovelace (RTX 40)",
            "Blackwell" => "Blackwell (RTX 50)",
            autre => autre,
        }
    }

    #[must_use]
    pub fn dlss(&self) -> &'static str {
        match (self.rtx, self.arch.as_str()) {
            (false, _) => "sans DLSS",
            (true, "Blackwell") => "DLSS + génération multi-images",
            (true, "Ada") => "DLSS + génération d'images",
            (true, _) => "DLSS",
        }
    }
}

/// Le nom réduit à ce qui désigne le modèle : sans « NVIDIA GeForce », mémoire ni Max-Q.
fn reduire(nom: &str) -> String {
    let nom = nom
        .to_ascii_uppercase()
        .replace("WITH MAX-Q DESIGN", " ")
        .replace("MAX-Q", " ");
    let mots: Vec<&str> = nom
        .split_whitespace()
        .filter(|m| !["NVIDIA", "GEFORCE", "GPU", "GB"].contains(m))
        .collect();
    let mut retenus = Vec::new();
    for (rang, mot) in mots.iter().enumerate() {
        // « 8GB » collé, ou « 8 » suivi de « GB » (déjà retiré ci-dessus).
        let colle = mot
            .strip_suffix("GB")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let nombre_de_go =
            rang + 1 == mots.len() && mot.len() <= 2 && mot.chars().all(|c| c.is_ascii_digit());
        if !colle && !nombre_de_go {
            retenus.push(*mot);
        }
    }
    retenus.join(" ")
}

/// Le modèle d'une carte d'après son nom Windows.
#[must_use]
pub fn trouver(nom: &str) -> Option<Modele> {
    let cle = reduire(nom);
    if cle.is_empty() {
        return None;
    }
    let modeles = serde_json::from_str::<Document>(TABLE)
        .map(|d| d.models)
        .unwrap_or_default();
    let sans_gtx = cle.replace("GTX ", "");
    let exact = modeles.iter().find(|m| reduire(&m.nom) == cle);
    exact
        .or_else(|| modeles.iter().find(|m| reduire(&m.nom) == sans_gtx))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_table_se_lit_et_reconnait_les_noms_de_windows() {
        let carte = trouver("NVIDIA GeForce RTX 4080 SUPER").unwrap();
        assert_eq!(carte.arch, "Ada");
        assert_eq!(carte.dlss(), "DLSS + génération d'images");
        assert_eq!(carte.memoire, ["GDDR6X"]);
        assert!(trouver("NVIDIA GeForce GTX 1060 6GB").is_some());
        assert!(trouver("AMD Radeon RX 7800 XT").is_none());
        assert!(trouver("").is_none());
    }
}
