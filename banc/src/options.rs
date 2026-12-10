//! Les options du banc, lues sur la ligne de commande. Sans option : préréglage Élevé, les trois définitions à la
//! suite, 20 secondes chacune, en plein écran. Avec un contrôle de stabilité, pas de rendu : la carte calcule et le
//! résultat est vérifié.

use std::time::Duration;

use serde::Serialize;

use crate::prereglage::Prereglage;

const DEFINITIONS: [u32; 3] = [1080, 1440, 2160];
const DUREE: Duration = Duration::from_secs(20);
const CHAUFFE: Duration = Duration::from_secs(3);
const AIDE: &str = "--banc [--qualite faible|moyen|eleve|ultra|tout] [--def 1080|1440|2160|tout] [--duree secondes] [--fenetre] [--calcul|--vram|--tenseurs|--transitions] [--auto-controle] [--precedent Go/s]";

/// Un contrôle de stabilité, à la place du rendu 3D.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Controle {
    /// Calcul vérifié à pleine puissance : les fautes du cœur.
    Calcul,
    /// Calcul seul, puis mémoire vidéo seule : données corrompues et bande passante.
    #[default]
    Memoire,
    /// Calcul INT8 des cœurs Tensor, vérifié bit à bit.
    Tenseurs,
    /// Repos puis rafales de plus en plus chargées : la stabilité quand la carte change d'état.
    Transitions,
}

/// Ce que le banc doit faire.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub prereglages: Vec<Prereglage>,
    pub definitions: Vec<u32>,
    pub duree: Duration,
    pub chauffe: Duration,
    pub fenetre: bool,
    pub controle: Option<Controle>,
    /// Des erreurs sont faites exprès : le contrôle doit toutes les retrouver.
    pub auto_controle: bool,
    /// Bande passante en lecture du palier mémoire précédent, en Go/s. Un nombre et non un fichier : le banc, qui
    /// peut tourner en administrateur, ne lit rien à un chemin reçu de l'extérieur.
    pub precedente_go_s: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            prereglages: vec![Prereglage::ELEVE],
            definitions: DEFINITIONS.to_vec(),
            duree: DUREE,
            chauffe: CHAUFFE,
            fenetre: false,
            controle: None,
            auto_controle: false,
            precedente_go_s: None,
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
                "--calcul" => options.controle = Some(Controle::Calcul),
                "--vram" => options.controle = Some(Controle::Memoire),
                "--tenseurs" => options.controle = Some(Controle::Tenseurs),
                "--transitions" => options.controle = Some(Controle::Transitions),
                "--auto-controle" => options.auto_controle = true,
                "--precedent" => {
                    let texte = valeur()?;
                    let debit = texte
                        .parse()
                        .ok()
                        .filter(|d: &f64| d.is_finite() && *d > 0.0)
                        .ok_or_else(|| format!("Bande passante invalide : « {texte} » (en Go/s)."))?;
                    options.precedente_go_s = Some(debit);
                }
                _ => return Err(format!("Option inconnue : « {argument} ». Utilisation : {AIDE}")),
            }
        }
        // Sans contrôle nommé, l'auto-contrôle porte sur la mémoire et le calcul ensemble.
        if options.auto_controle && options.controle.is_none() {
            options.controle = Some(Controle::Memoire);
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
            "--precedent -1",
            "--precedent nan",
            "--precedent inf",
            "--precedent palier.json",
        ] {
            assert!(lire(faux).is_err(), "{faux}");
        }
    }

    #[test]
    fn les_controles_de_stabilite_se_choisissent() {
        for (texte, controle) in [
            ("--calcul", Controle::Calcul),
            ("--vram", Controle::Memoire),
            ("--tenseurs", Controle::Tenseurs),
            ("--transitions", Controle::Transitions),
        ] {
            assert_eq!(lire(texte).unwrap().controle, Some(controle), "{texte}");
        }
        let options = lire("--vram --duree 90 --precedent 702.4").unwrap();
        assert_eq!(options.precedente_go_s, Some(702.4));
        assert_eq!(options.duree, Duration::from_secs(90));
    }

    #[test]
    fn l_auto_controle_seul_porte_sur_la_memoire_et_garde_un_controle_nomme() {
        assert_eq!(lire("--auto-controle").unwrap().controle, Some(Controle::Memoire));
        let options = lire("--transitions --auto-controle").unwrap();
        assert_eq!(options.controle, Some(Controle::Transitions));
        assert!(options.auto_controle);
    }
}
