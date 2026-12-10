//! Les options du banc, lues sur la ligne de commande. Sans option : préréglage Élevé, les trois définitions à la
//! suite, 20 secondes chacune, en plein écran.

use std::time::Duration;

use crate::prereglage::Prereglage;

const DEFINITIONS: [u32; 3] = [1080, 1440, 2160];
const DUREE: Duration = Duration::from_secs(20);
const CHAUFFE: Duration = Duration::from_secs(3);
const AIDE: &str = "--banc [--qualite faible|moyen|eleve|ultra|tout] [--def 1080|1440|2160|tout] [--duree secondes] [--fenetre]";

/// Ce que le banc doit faire.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub prereglages: Vec<Prereglage>,
    pub definitions: Vec<u32>,
    pub duree: Duration,
    pub chauffe: Duration,
    pub fenetre: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            prereglages: vec![Prereglage::ELEVE],
            definitions: DEFINITIONS.to_vec(),
            duree: DUREE,
            chauffe: CHAUFFE,
            fenetre: false,
        }
    }
}

/// La taille du rendu (16:9) d'une définition.
#[must_use]
pub fn taille(definition: u32) -> (u32, u32) {
    match definition {
        1440 => (2560, 1440),
        2160 => (3840, 2160),
        _ => (1920, 1080),
    }
}

/// Le nom d'une définition dans les rapports.
#[must_use]
pub fn libelle(definition: u32) -> String {
    if definition == 2160 {
        "4K (2160p)".to_owned()
    } else {
        format!("{definition}p")
    }
}

/// La liste séparée par des virgules, sans doublon ; « tout » donne `toutes`.
fn liste<T: Copy + PartialEq>(
    texte: &str,
    toutes: &[T],
    lire: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    if texte.eq_ignore_ascii_case("tout") {
        return Ok(toutes.to_vec());
    }
    let mut retenues = Vec::new();
    for element in texte.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let valeur = lire(element)?;
        if !retenues.contains(&valeur) {
            retenues.push(valeur);
        }
    }
    if retenues.is_empty() {
        return Err("Liste vide.".to_owned());
    }
    Ok(retenues)
}

fn definition(texte: &str) -> Result<u32, String> {
    let texte_net = texte.to_ascii_lowercase();
    let texte_net = texte_net.trim_end_matches('p');
    let valeur = if texte_net == "4k" {
        Ok(2160)
    } else {
        texte_net.parse()
    };
    valeur
        .ok()
        .filter(|v| DEFINITIONS.contains(v))
        .ok_or_else(|| format!("Définition invalide : « {texte} » (1080, 1440, 2160 ou tout)."))
}

impl Options {
    /// # Errors
    /// Option inconnue ou valeur refusée, en français.
    pub fn lire(arguments: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut reste = arguments.iter();
        while let Some(argument) = reste.next() {
            let nom = argument.to_ascii_lowercase();
            let mut valeur = || {
                reste
                    .next()
                    .ok_or_else(|| format!("Valeur manquante après {nom}."))
            };
            match nom.as_str() {
                "--qualite" => {
                    options.prereglages = liste(valeur()?, &Prereglage::TOUS, |t| {
                        Prereglage::trouver(t).ok_or_else(|| {
                            format!("Qualité invalide : « {t} » (faible, moyen, eleve, ultra ou tout).")
                        })
                    })?;
                }
                "--def" => options.definitions = liste(valeur()?, &DEFINITIONS, definition)?,
                "--duree" => {
                    let texte = valeur()?;
                    let secondes = texte
                        .parse()
                        .ok()
                        .filter(|s| (5..=3600).contains(s))
                        .ok_or_else(|| format!("Durée invalide : « {texte} » (de 5 à 3600 secondes)."))?;
                    options.duree = Duration::from_secs(secondes);
                }
                "--fenetre" => options.fenetre = true,
                _ => return Err(format!("Option inconnue : « {argument} ». Utilisation : {AIDE}")),
            }
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(texte: &str) -> Result<Options, String> {
        Options::lire(&texte.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn sans_option_le_banc_fait_l_eleve_aux_trois_definitions() {
        assert_eq!(lire("").unwrap(), Options::default());
    }

    #[test]
    fn les_listes_et_la_duree_se_lisent() {
        let options = lire("--qualite faible,ultra,faible --def 4k --duree 5 --fenetre").unwrap();
        assert_eq!(options.prereglages, [Prereglage::FAIBLE, Prereglage::ULTRA]);
        assert_eq!(options.definitions, [2160]);
        assert_eq!(options.duree, Duration::from_secs(5));
        assert!(options.fenetre);
        assert_eq!(lire("--def tout").unwrap().definitions, DEFINITIONS);
    }

    #[test]
    fn une_valeur_hors_bornes_ou_inconnue_est_refusee() {
        for faux in [
            "--duree 4",
            "--duree 3601",
            "--duree x",
            "--def 720",
            "--qualite",
            "--sortie a.json",
            "--def ,",
        ] {
            assert!(lire(faux).is_err(), "{faux}");
        }
    }
}
