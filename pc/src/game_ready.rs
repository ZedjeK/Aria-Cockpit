//! Le dernier pilote Game Ready de NVIDIA, comparé au pilote installé. Ce module ne fait aucune requête : il lit la
//! réponse du service de recherche du site NVIDIA (non officiel, celui qu'utilise sa page de téléchargement) et la table
//! des modèles (`config/gpus/nvidia-gpu-data.json`, du dépôt public ZenitH-AT/nvidia-data), qui donne l'identifiant de
//! modèle que le service attend. La table embarquée sert quand la plus récente est injoignable.

use serde::Serialize;
use serde_json::Value;

/// La table des modèles embarquée.
pub const TABLE_EMBARQUEE: &str = include_str!("../../config/gpus/nvidia-gpu-data.json");

/// Une entrée « Game Ready » de la réponse du service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pilote {
    pub version: String,
    /// « 06/10/2026 » ; vide si la date n'a pas pu se lire.
    pub date: String,
    pub telechargement: String,
    pub details: Option<String>,
    pub taille: Option<String>,
}

/// « NVIDIA GeForce RTX 4080 Super (TM) 16GB » devient « GeForce RTX 4080 SUPER », le format de la table.
#[must_use]
pub fn normaliser(nom: &str) -> String {
    let mut n = nom.trim();
    if n.len() >= 7 && n.get(..7).is_some_and(|d| d.eq_ignore_ascii_case("NVIDIA ")) {
        n = n.get(7..).unwrap_or(n).trim_start();
    }
    let mut texte = n.to_owned();
    // Les suffixes se retirent un à un, du dernier au premier.
    loop {
        let avant = texte.len();
        let bas = texte.to_lowercase();
        // Une taille de mémoire : « 16GB ».
        if let Some(p) = bas.rfind(' ')
            && bas.get(p + 1..).is_some_and(|s| {
                s.len() > 2 && s.ends_with("gb") && s[..s.len() - 2].chars().all(|c| c.is_ascii_digit())
            })
        {
            texte.truncate(p);
        }
        // Une marque déposée : « (TM) », « (R) ».
        if let Some(p) = texte.rfind(" (")
            && texte.ends_with(')')
            && texte
                .get(p + 2..texte.len() - 1)
                .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_uppercase()))
        {
            texte.truncate(p);
        }
        for suffixe in [" with max-q design", " collectors edition"] {
            if texte.to_lowercase().ends_with(suffixe) {
                texte.truncate(texte.len() - suffixe.len());
            }
        }
        if texte.len() == avant {
            break;
        }
    }
    // « Super » devient « SUPER », mot entier seulement.
    texte
        .split(' ')
        .map(|mot| {
            if mot.eq_ignore_ascii_case("super") {
                "SUPER"
            } else {
                mot
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

/// L'identifiant de modèle : d'abord dans la catégorie de la machine (portable ou fixe), puis dans l'autre (carte externe).
#[must_use]
pub fn identifiant_de_modele(table: &Value, nom: &str, portable: bool) -> Option<u32> {
    let categories: [&str; 2] = if portable {
        ["notebook", "desktop"]
    } else {
        ["desktop", "notebook"]
    };
    categories.iter().find_map(|categorie| {
        table
            .get(categorie)?
            .as_object()?
            .iter()
            .find(|(modele, _)| modele.eq_ignore_ascii_case(nom))
            .and_then(|(_, id)| match id {
                Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            })
    })
}

fn texte(info: &Value, propriete: &str) -> Option<String> {
    match info.get(propriete)? {
        Value::String(s) => Some(decoder(s)),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Les `%xx` du service (« %20 ») redeviennent des caractères.
fn decoder(brut: &str) -> String {
    let octets = brut.as_bytes();
    let mut sortie: Vec<u8> = Vec::with_capacity(octets.len());
    let mut i = 0;
    while let Some(&o) = octets.get(i) {
        let code = (o == b'%')
            .then(|| octets.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match code {
            Some(c) => {
                sortie.push(c);
                i += 3;
            }
            None => {
                sortie.push(o);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

/// « 2026 October 6 » (le format du service) devient « 06/10/2026 ».
fn lire_la_date(texte: &str) -> String {
    const MOIS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let mots: Vec<&str> = texte.split([' ', ',']).filter(|m| !m.is_empty()).collect();
    let (Some(annee), Some(mois), Some(jour)) = (mots.first(), mots.get(1), mots.get(2)) else {
        return String::new();
    };
    let rang = MOIS.iter().position(|m| m.eq_ignore_ascii_case(mois));
    match (annee.parse::<u32>(), rang, jour.parse::<u32>()) {
        (Ok(a), Some(m), Ok(j)) if (1..=31).contains(&j) => format!("{j:02}/{:02}/{a}", m + 1),
        _ => String::new(),
    }
}

/// La page de détails en français plutôt qu'en anglais britannique.
fn en_francais(url: &str) -> String {
    for langue in ["en-gb", "en-us", "en-in"] {
        let ancien = format!("/{langue}/drivers/");
        if url.contains(&ancien) {
            return url.replacen(&ancien, "/fr-fr/drivers/", 1);
        }
    }
    url.to_owned()
}

/// Le premier pilote « Game Ready » stable de la réponse (`IsCRD` 0 : Game Ready, 1 : Studio ; pas une bêta).
#[must_use]
pub fn dernier_game_ready(reponse: &str) -> Option<Pilote> {
    let document: Value = serde_json::from_str(reponse).ok()?;
    document.get("IDS")?.as_array()?.iter().find_map(|entree| {
        let info = entree.get("downloadInfo")?;
        if texte(info, "IsCRD")? != "0" || texte(info, "IsBeta").as_deref() == Some("1") {
            return None;
        }
        Some(Pilote {
            version: texte(info, "Version")?,
            date: texte(info, "ReleaseDateTime")
                .map(|d| lire_la_date(&d))
                .unwrap_or_default(),
            telechargement: texte(info, "DownloadURL")?,
            details: texte(info, "DetailsURL").map(|u| en_francais(&u)),
            taille: texte(info, "DownloadURLFileSize"),
        })
    })
}

fn composantes(version: &str) -> Option<Vec<u32>> {
    let v: Vec<u32> = version
        .trim()
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    (!v.is_empty()).then_some(v)
}

/// `candidat` est-il une version plus récente que `installe` ? Faux si l'une des deux ne se lit pas.
#[must_use]
pub fn est_plus_recent(candidat: &str, installe: &str) -> bool {
    match (composantes(candidat), composantes(installe)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// Une adresse peut-elle s'ouvrir ? Pas d'ici : le socle vérifie l'hôte. Mais seule une adresse HTTPS vient du service.
#[must_use]
pub fn adresse_https(url: &str) -> bool {
    url.get(..8).is_some_and(|d| d.eq_ignore_ascii_case("https://"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_noms_de_cartes_se_ramenent_au_format_de_la_table() {
        let cas = [
            ("NVIDIA GeForce RTX 4080 SUPER", "GeForce RTX 4080 SUPER"),
            (
                "NVIDIA GeForce RTX 4080 Super (TM) 16GB",
                "GeForce RTX 4080 SUPER",
            ),
            (
                "NVIDIA GeForce RTX 3060 Laptop GPU",
                "GeForce RTX 3060 Laptop GPU",
            ),
            ("NVIDIA GeForce RTX 4070 with Max-Q Design", "GeForce RTX 4070"),
            ("  nvidia GeForce GTX 1660 Super ", "GeForce GTX 1660 SUPER"),
            ("GeForce GTX 1080 Ti", "GeForce GTX 1080 Ti"),
        ];
        for (brut, attendu) in cas {
            assert_eq!(normaliser(brut), attendu, "{brut}");
        }
    }

    #[test]
    fn la_table_embarquee_donne_l_identifiant_et_cherche_dans_l_autre_categorie() {
        let table: Value = serde_json::from_str(TABLE_EMBARQUEE).unwrap();
        let fixe = identifiant_de_modele(&table, "GeForce RTX 4080 SUPER", false).unwrap();
        assert!(fixe > 0);
        assert_eq!(
            identifiant_de_modele(&table, "geforce rtx 4080 super", true),
            Some(fixe)
        );
        assert_eq!(identifiant_de_modele(&table, "GeForce RTX 9999", false), None);
    }

    const REPONSE: &str = r#"{"Success":"1","IDS":[
        {"downloadInfo":{"IsCRD":"1","Version":"621.50","DownloadURL":"https://x/studio.exe"}},
        {"downloadInfo":{"IsCRD":"0","IsBeta":"1","Version":"621.60","DownloadURL":"https://x/beta.exe"}},
        {"downloadInfo":{"IsCRD":"0","IsBeta":"0","Version":"621.40","ReleaseDateTime":"2026 October 6",
          "DownloadURL":"https%3A%2F%2Fus.download.nvidia.com%2Fx%2F621.40.exe","DownloadURLFileSize":"1.0 GB",
          "DetailsURL":"https://www.nvidia.com/en-gb/drivers/details/260000/"}}]}"#;

    #[test]
    fn le_premier_game_ready_stable_est_retenu() {
        let p = dernier_game_ready(REPONSE).unwrap();
        assert_eq!(p.version, "621.40");
        assert_eq!(p.date, "06/10/2026");
        assert_eq!(p.telechargement, "https://us.download.nvidia.com/x/621.40.exe");
        assert_eq!(
            p.details.as_deref(),
            Some("https://www.nvidia.com/fr-fr/drivers/details/260000/")
        );
        assert_eq!(p.taille.as_deref(), Some("1.0 GB"));
        assert!(dernier_game_ready("pas du json").is_none());
        assert!(dernier_game_ready(r#"{"IDS":[]}"#).is_none());
        assert!(
            dernier_game_ready(r#"{"IDS":[{"downloadInfo":{"IsCRD":"1","Version":"1","DownloadURL":"u"}}]}"#)
                .is_none()
        );
    }

    #[test]
    fn les_versions_se_comparent_chiffre_par_chiffre() {
        assert!(est_plus_recent("621.40", "610.88"));
        assert!(est_plus_recent("1000.1", "999.9"));
        assert!(!est_plus_recent("621.40", "621.40"));
        assert!(!est_plus_recent("610.88", "621.40"));
        assert!(est_plus_recent("621.40.1", "621.40"));
        assert!(!est_plus_recent("pas une version", "1.0"));
        assert!(!est_plus_recent("1.0", ""));
    }

    #[test]
    fn seules_les_adresses_https_du_service_sont_proposees() {
        assert!(adresse_https("https://us.download.nvidia.com/x.exe"));
        assert!(!adresse_https("http://x/y.exe"));
        assert!(!adresse_https("javascript:alert(1)"));
    }
}
