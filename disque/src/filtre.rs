//! Les filtres d'une analyse : ce qu'elle laisse de côté pendant la lecture. L'arborescence, la carte, les plus gros
//! fichiers et les types disent ainsi la même chose.

use regex::{Regex, RegexBuilder};
use regex_syntax::ast::ErrorKind;
use serde::{Deserialize, Serialize};

use crate::lecture::Element;

/// Plus de motifs, ou plus longs, ne servent à personne : la demande est refusée.
const MOTIFS_MAX: usize = 100;
const LONGUEUR_MAX: usize = 260;

/// Les filtres tels que la page les envoie.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filtres {
    /// Des noms de dossiers ou de fichiers à ignorer, jokers « * » et « ? » permis. Un dossier exclu n'est pas parcouru.
    pub exclure: Vec<String>,
    /// S'il y en a, seuls les fichiers qui portent l'un de ces noms sont comptés.
    pub inclure: Vec<String>,
    /// Une expression régulière que le nom du fichier doit contenir, majuscules ou non.
    pub expression: String,
    /// Les fichiers plus petits, en octets, sont ignorés.
    pub taille_min: u64,
    /// Les fichiers modifiés depuis moins de jours que cela sont ignorés.
    pub age_min_jours: u32,
}

/// Les filtres vérifiés, prêts pour l'analyse.
#[derive(Debug, Clone, Default)]
pub struct Filtre {
    exclure: Vec<Vec<char>>,
    inclure: Vec<Vec<char>>,
    expression: Option<Regex>,
    taille_min: u64,
    /// La date de modification la plus récente admise.
    modifie_max: Option<i64>,
}

impl Filtres {
    /// Vérifie les filtres. `maintenant` : la date de l'analyse, en secondes Unix.
    ///
    /// # Errors
    /// Un motif qui contient un chemin, ou une expression régulière fausse : le message dit quoi corriger.
    pub fn preparer(&self, maintenant: i64) -> Result<Filtre, String> {
        let expression = self.expression.trim();
        Ok(Filtre {
            exclure: motifs(self.exclure.iter().map(String::as_str))?,
            inclure: motifs(self.inclure.iter().map(String::as_str))?,
            expression: (!expression.is_empty())
                .then(|| compiler(expression))
                .transpose()?,
            taille_min: self.taille_min,
            modifie_max: (self.age_min_jours > 0)
                .then(|| maintenant.saturating_sub(i64::from(self.age_min_jours) * 86_400)),
        })
    }
}

/// Vérifie des noms, jokers compris, et les prépare pour [`suit`]. Ceux qui sont vides sont laissés.
///
/// # Errors
/// Trop de noms, un nom trop long, ou un chemin.
pub(crate) fn motifs<'a>(liste: impl Iterator<Item = &'a str>) -> Result<Vec<Vec<char>>, String> {
    let propres: Vec<&str> = liste.map(str::trim).filter(|m| !m.is_empty()).collect();
    if propres.len() > MOTIFS_MAX {
        return Err(format!("Trop de noms à la fois : {MOTIFS_MAX} au plus."));
    }
    propres
        .into_iter()
        .map(|m| {
            if m.contains(['/', '\\']) {
                Err(format!("« {m} » : écris un nom, pas un chemin."))
            } else if m.chars().count() > LONGUEUR_MAX {
                Err(format!("Nom trop long : {LONGUEUR_MAX} caractères au plus."))
            } else {
                Ok(m.chars().flat_map(char::to_lowercase).collect())
            }
        })
        .collect()
}

/// Prépare une expression régulière qui ne distingue pas les majuscules.
///
/// # Errors
/// L'expression est fausse, trop longue ou trop lourde.
pub(crate) fn compiler(expression: &str) -> Result<Regex, String> {
    if expression.chars().count() > LONGUEUR_MAX {
        return Err(format!(
            "Expression trop longue : {LONGUEUR_MAX} caractères au plus."
        ));
    }
    if let Err(erreur) = regex_syntax::Parser::new().parse(expression) {
        return Err(format!("Expression régulière invalide : {}.", raison(&erreur)));
    }
    RegexBuilder::new(expression)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
        .map_err(|_| "Expression régulière trop lourde : simplifie-la.".to_owned())
}

fn raison(erreur: &regex_syntax::Error) -> &'static str {
    let regex_syntax::Error::Parse(erreur) = erreur else {
        return "un de ses éléments n'est pas reconnu";
    };
    match erreur.kind() {
        ErrorKind::GroupUnclosed => "une parenthèse n'est pas fermée",
        ErrorKind::GroupUnopened => "une parenthèse se ferme sans avoir été ouverte",
        ErrorKind::ClassUnclosed => "un crochet n'est pas fermé",
        ErrorKind::ClassRangeInvalid => "une plage de caractères est à l'envers",
        ErrorKind::RepetitionMissing => "« * », « + » ou « ? » n'a rien devant",
        ErrorKind::RepetitionCountInvalid
        | ErrorKind::RepetitionCountUnclosed
        | ErrorKind::RepetitionCountDecimalEmpty
        | ErrorKind::DecimalInvalid
        | ErrorKind::DecimalEmpty => "un nombre de répétitions entre accolades est faux",
        ErrorKind::EscapeUnexpectedEof => "« \\ » est tout à la fin",
        ErrorKind::EscapeUnrecognized => "un caractère après « \\ » n'est pas reconnu",
        ErrorKind::UnsupportedLookAround | ErrorKind::UnsupportedBackreference => {
            "les renvois et les regards avant ou arrière ne sont pas pris en charge"
        }
        _ => "un de ses éléments n'est pas reconnu",
    }
}

/// Le nom suit-il le motif ? « * » vaut n'importe quelle suite, « ? » un caractère. Le temps reste borné par le produit
/// des deux longueurs, quel que soit le nombre d'étoiles.
pub(crate) fn suit(motif: &[char], nom: &[char]) -> bool {
    let (mut m, mut n) = (0, 0);
    let mut reprise: Option<(usize, usize)> = None;
    while let Some(c) = nom.get(n) {
        match motif.get(m) {
            Some('*') => {
                reprise = Some((m + 1, n));
                m += 1;
            }
            Some(attendu) if *attendu == '?' || attendu == c => {
                m += 1;
                n += 1;
            }
            _ => {
                // L'étoile d'avant avale un caractère de plus.
                let Some((apres, debut)) = reprise else {
                    return false;
                };
                reprise = Some((apres, debut + 1));
                m = apres;
                n = debut + 1;
            }
        }
    }
    motif.get(m..).is_none_or(|reste| reste.iter().all(|c| *c == '*'))
}

pub(crate) fn minuscules(nom: &[u16]) -> Vec<char> {
    char::decode_utf16(nom.iter().copied())
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .flat_map(char::to_lowercase)
        .collect()
}

impl Filtre {
    /// Rien n'est laissé de côté.
    #[must_use]
    pub fn inactif(&self) -> bool {
        self.exclure.is_empty() && !self.choisit_les_fichiers()
    }

    /// Un filtre porte sur les fichiers eux-mêmes : un dossier où aucun n'est retenu ne se montre pas.
    #[must_use]
    pub fn choisit_les_fichiers(&self) -> bool {
        !self.inclure.is_empty()
            || self.expression.is_some()
            || self.taille_min > 0
            || self.modifie_max.is_some()
    }

    /// Ce dossier est-il à parcourir ?
    #[must_use]
    pub fn garde_le_dossier(&self, nom: &[u16]) -> bool {
        self.exclure.is_empty() || {
            let nom = minuscules(nom);
            !self.exclure.iter().any(|m| suit(m, &nom))
        }
    }

    /// Ce fichier est-il à compter ?
    #[must_use]
    pub fn garde_le_fichier(&self, e: &Element<'_>) -> bool {
        if e.taille < self.taille_min || self.modifie_max.is_some_and(|max| e.modifie > max) {
            return false;
        }
        if !self.exclure.is_empty() || !self.inclure.is_empty() {
            let nom = minuscules(e.nom);
            if self.exclure.iter().any(|m| suit(m, &nom))
                || !(self.inclure.is_empty() || self.inclure.iter().any(|m| suit(m, &nom)))
            {
                return false;
            }
        }
        self.expression
            .as_ref()
            .is_none_or(|r| r.is_match(&String::from_utf16_lossy(e.nom)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lecture::Genre;

    const MAINTENANT: i64 = 2_000_000_000;

    fn liste(noms: &[&str]) -> Vec<String> {
        noms.iter().map(|n| (*n).to_owned()).collect()
    }

    fn garde(filtres: &Filtres, nom: &str, taille: u64, modifie: i64) -> bool {
        let nom: Vec<u16> = nom.encode_utf16().collect();
        filtres.preparer(MAINTENANT).unwrap().garde_le_fichier(&Element {
            nom: &nom,
            genre: Genre::Fichier,
            taille,
            place: taille,
            modifie,
            en_ligne: false,
        })
    }

    #[test]
    fn les_jokers_se_lisent_comme_dans_l_explorateur() {
        let va = |motif: &str, nom: &str| {
            suit(
                &motif.chars().collect::<Vec<_>>(),
                &nom.chars().collect::<Vec<_>>(),
            )
        };
        for (motif, nom) in [
            ("*.iso", "a.iso"),
            ("*", ""),
            ("a*c*e", "abcde"),
            ("?a", "ba"),
            ("*ab", "aab"),
            ("n[1].txt", "n[1].txt"),
            ("été*", "été 2024"),
        ] {
            assert!(va(motif, nom), "{motif} et {nom}");
        }
        for (motif, nom) in [
            ("*.iso", "a.iso.txt"),
            ("?", ""),
            ("abc", "ab"),
            ("ab", "abc"),
            ("a*b", "ac"),
        ] {
            assert!(!va(motif, nom), "{motif} et {nom}");
        }
        // Un motif fait pour ralentir finit quand même aussitôt.
        assert!(!va(&"*a".repeat(100), &"b".repeat(255)));
    }

    #[test]
    fn chaque_critere_ecarte_ce_qu_il_doit() {
        let exclure = Filtres {
            exclure: liste(&[" *.ISO ", "", "node_modules"]),
            ..Filtres::default()
        };
        assert!(!garde(&exclure, "Windows.iso", 1, 1));
        assert!(garde(&exclure, "a.txt", 1, 1));
        let pret = exclure.preparer(MAINTENANT).unwrap();
        assert!(!pret.garde_le_dossier(&"Node_Modules".encode_utf16().collect::<Vec<_>>()));
        assert!(!pret.choisit_les_fichiers() && !pret.inactif());

        let inclure = Filtres {
            inclure: liste(&["*.mkv", "*.mp4"]),
            ..Filtres::default()
        };
        assert!(garde(&inclure, "Film.MP4", 1, 1) && !garde(&inclure, "a.txt", 1, 1));

        let expression = Filtres {
            expression: r"^img_\d+".to_owned(),
            ..Filtres::default()
        };
        assert!(garde(&expression, "IMG_042.jpg", 1, 1) && !garde(&expression, "mon img_1", 1, 1));

        let taille = Filtres {
            taille_min: 100,
            ..Filtres::default()
        };
        assert!(garde(&taille, "a", 100, 1) && !garde(&taille, "a", 99, 1));

        let age = Filtres {
            age_min_jours: 30,
            ..Filtres::default()
        };
        assert!(garde(&age, "a", 1, MAINTENANT - 30 * 86_400));
        assert!(!garde(&age, "a", 1, MAINTENANT - 29 * 86_400));
        assert!(Filtres::default().preparer(MAINTENANT).unwrap().inactif());
    }

    #[test]
    fn une_demande_fausse_dit_quoi_corriger() {
        let erreur = |expression: &str| {
            Filtres {
                expression: expression.to_owned(),
                ..Filtres::default()
            }
            .preparer(MAINTENANT)
            .unwrap_err()
        };
        assert!(erreur("(a").contains("parenthèse n'est pas fermée"));
        assert!(erreur("a)").contains("sans avoir été ouverte"));
        assert!(erreur("[a").contains("crochet"));
        assert!(erreur("*a").contains("rien devant"));
        assert!(erreur(r"a\").contains("tout à la fin"));
        assert!(erreur("(?=a)").contains("regards"));
        assert!(erreur("(a{1000}){1000}").contains("trop lourde"));
        assert!(erreur(&"a".repeat(300)).contains("trop longue"));
        let chemin = Filtres {
            exclure: liste(&[r"C:\Windows"]),
            ..Filtres::default()
        };
        assert!(chemin.preparer(MAINTENANT).unwrap_err().contains("pas un chemin"));
        let trop = Filtres {
            inclure: vec!["a".to_owned(); MOTIFS_MAX + 1],
            ..Filtres::default()
        };
        assert!(trop.preparer(MAINTENANT).is_err());
    }
}
