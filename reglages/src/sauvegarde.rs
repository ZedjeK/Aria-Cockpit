//! Les sauvegardes des réglages (`Sauvegardes\sauvegarde_*.json`), au format de la 0.30 : les anciennes se relisent.

use std::path::Path;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

use crate::fichiers;
use crate::moteur::Categorie;

/// Une sauvegarde plus grosse n'en est pas une.
const TAILLE_MAX: u64 = 1024 * 1024;
const PREFIXE: &str = "sauvegarde_";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Entree {
    pub id: String,
    pub display_name: String,
    pub category: Categorie,
    pub raw: String,
    pub display: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Sauvegarde {
    pub created_at: String,
    #[serde(default)]
    pub computer: String,
    #[serde(default)]
    pub reason: String,
    pub entries: Vec<Entree>,
}

/// Un nom de sauvegarde, jamais un chemin.
fn nom_valide(nom: &str) -> bool {
    nom.strip_prefix(PREFIXE)
        .and_then(|n| n.strip_suffix(".json"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit() || c == b'-' || c == b'_'))
}

/// Écrit une sauvegarde neuve et rend son nom de fichier.
///
/// # Errors
/// L'écriture échoue : l'appelant ne doit alors rien modifier.
pub fn enregistrer(
    dossier: &Path,
    quand: OffsetDateTime,
    ordinateur: &str,
    motif: &str,
    entrees: Vec<Entree>,
) -> Result<String, String> {
    let sauvegarde = Sauvegarde {
        created_at: quand.format(&Rfc3339).map_err(|e| e.to_string())?,
        computer: ordinateur.to_owned(),
        reason: motif.to_owned(),
        entries: entrees,
    };
    let texte = serde_json::to_string_pretty(&sauvegarde).map_err(|e| e.to_string())?;
    let horodatage = quand
        .format(format_description!("[year]-[month]-[day]_[hour][minute][second]"))
        .map_err(|e| e.to_string())?;
    let mut derniere = String::new();
    // Deux sauvegardes dans la même seconde : la suivante prend un numéro.
    for rang in 0..20 {
        let suite = if rang == 0 {
            String::new()
        } else {
            format!("-{rang}")
        };
        let nom = format!("{PREFIXE}{horodatage}{suite}.json");
        match fichiers::ecrire_neuf(dossier, &nom, texte.as_bytes()) {
            Ok(_) => return Ok(nom),
            Err(e) => derniere = e,
        }
    }
    Err(derniere)
}

/// # Errors
/// Nom refusé, fichier illisible ou mal formé.
pub fn charger(dossier: &Path, nom: &str) -> Result<Sauvegarde, String> {
    if !nom_valide(nom) {
        return Err(format!("« {nom} » n'est pas une sauvegarde."));
    }
    let texte = fichiers::lire_borne(dossier, nom, TAILLE_MAX)?;
    serde_json::from_str(texte.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Sauvegarde {nom} illisible : {e}"))
}

/// Les noms des sauvegardes, la plus récente d'abord.
#[must_use]
pub fn lister(dossier: &Path) -> Vec<String> {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut noms: Vec<String> = entrees
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| nom_valide(n))
        .collect();
    noms.sort_unstable_by(|a, b| b.cmp(a));
    noms
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn entree() -> Entree {
        Entree {
            id: "windows.gamemode".to_owned(),
            display_name: "Mode Jeu".to_owned(),
            category: Categorie::Windows,
            raw: "0".to_owned(),
            display: "Désactivé".to_owned(),
        }
    }

    #[test]
    fn une_sauvegarde_de_la_0_30_se_relit() {
        let dossier = tempfile::tempdir().unwrap();
        let ancienne = r#"{
          "CreatedAt": "2026-11-18T23:04:29.4799368+01:00",
          "Computer": "PC-ESSAI",
          "Reason": "Avant réglage GPU",
          "Entries": [ { "Id": "nvidia.gputuning", "DisplayName": "Carte", "Category": "Nvidia",
            "Raw": "p=320000;c=0", "Display": "320 W", "Value": { "Raw": "p=320000;c=0", "Display": "320 W" } } ]
        }"#;
        std::fs::write(dossier.path().join("sauvegarde_2026-11-18_230429.json"), ancienne).unwrap();
        let lue = charger(dossier.path(), "sauvegarde_2026-11-18_230429.json").unwrap();
        assert_eq!(lue.reason, "Avant réglage GPU");
        assert_eq!(lue.entries[0].category, Categorie::Nvidia);
        assert_eq!(lue.entries[0].raw, "p=320000;c=0");
    }

    #[test]
    fn deux_sauvegardes_de_la_meme_seconde_se_gardent() {
        let dossier = tempfile::tempdir().unwrap();
        let quand = datetime!(2026-12-10 21:30:05 +01:00);
        let ecrire = || enregistrer(dossier.path(), quand, "PC", "Avant", vec![entree()]).unwrap();
        let premiere = ecrire();
        let seconde = ecrire();
        assert_eq!(premiere, "sauvegarde_2026-12-10_213005.json");
        assert_eq!(seconde, "sauvegarde_2026-12-10_213005-1.json");
        assert_eq!(lister(dossier.path()).len(), 2);
        assert_eq!(charger(dossier.path(), &premiere).unwrap().entries, [entree()]);
    }

    #[test]
    fn seul_un_nom_de_sauvegarde_est_charge() {
        let dossier = tempfile::tempdir().unwrap();
        for nom in [
            r"..\reglages.json",
            "sauvegarde_..\\x.json",
            "reglages.json",
            "sauvegarde_.json",
        ] {
            assert!(charger(dossier.path(), nom).is_err(), "{nom}");
        }
    }
}
