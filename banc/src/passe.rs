//! La mesure : les préréglages et les définitions demandés, l'un après l'autre, et le rapport en JSON.
//!
//! Le rapport s'écrit sur la sortie standard, que l'appli lit : le banc, qui peut tourner en administrateur, n'écrit
//! aucun fichier à un chemin reçu de l'extérieur.

use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::w;

use crate::appareil::{Appareil, Carte, Resultat};
use crate::fenetre::{self, Contexte, Fenetre};
use crate::images::Verification;
use crate::mesures::{self, Resume, Temps};
use crate::options::{Options, libelle, taille};
use crate::rendu::Rendu;
use crate::stabilite::{self, verdict::Stabilite};

/// Intervalle entre deux images de contrôle.
const INTERVALLE_DE_CONTROLE: Duration = Duration::from_secs(3);

pub const TERMINE: &str = "terminé";
pub const INTERROMPU: &str = "interrompu";
pub const ERREUR: &str = "erreur";

/// Le résultat d'une passe.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Passe {
    pub qualite: String,
    pub definition: String,
    pub largeur: u32,
    pub hauteur: u32,
    #[serde(flatten)]
    pub mesure: Resume,
    pub verifications: u32,
    pub erreurs_calcul: u32,
    pub pixels_differents: u64,
    pub references_ajustees: u32,
    /// Secondes de mesure passées hors du premier plan.
    pub arriere_plan_s: f64,
    pub plafond: Option<String>,
}

/// Le rapport du banc.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rapport {
    pub outil: String,
    pub version: String,
    pub statut: String,
    pub options: String,
    pub carte: Option<Carte>,
    pub contexte: Option<Contexte>,
    pub resultats: Vec<Passe>,
    /// Le verdict d'un contrôle de stabilité, à la place des passes de rendu.
    pub stabilite: Option<Stabilite>,
    pub remarques: Vec<String>,
    pub erreurs: Vec<String>,
}

/// Ce que le banc qui reste ouvert garde d'une passe à l'autre : sa fenêtre et, une fois créé, de quoi y dessiner.
/// Rien n'est refermé entre deux passes : le pilote note une erreur à chaque fermeture.
pub(crate) struct Hote<'a> {
    ecran: &'a Fenetre,
    dessin: Option<(Appareil, Rendu)>,
}

impl<'a> Hote<'a> {
    pub(crate) fn nouveau(ecran: &'a Fenetre) -> Self {
        Self { ecran, dessin: None }
    }
}

/// Lance le banc avec les arguments donnés et rend son rapport, quoi qu'il arrive.
#[must_use]
pub fn executer(arguments: &[String]) -> Rapport {
    jouer(arguments, None)
}

/// Une passe dans la fenêtre déjà ouverte.
pub(crate) fn executer_dans(arguments: &[String], hote: &mut Hote<'_>) -> Rapport {
    jouer(arguments, Some(hote))
}

fn jouer(arguments: &[String], hote: Option<&mut Hote<'_>>) -> Rapport {
    let mut rapport = Rapport {
        outil: "Aria-Bench".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        options: arguments.join(" "),
        ..Rapport::default()
    };
    let issue = Options::lire(arguments).and_then(|options| match (options.controle, hote) {
        (Some(controle), Some(hote)) => {
            // La fenêtre reste ; elle s'assombrit pendant que le contrôle calcule.
            hote.dessin
                .as_mut()
                .map_or(Ok(()), |(appareil, _)| appareil.ecran_sombre())?;
            stabilite::controler(controle, &options, &mut rapport, Some(hote.ecran))
        }
        (Some(controle), None) => stabilite::controler(controle, &options, &mut rapport, None),
        (None, Some(hote)) => mesurer(&options, &mut rapport, hote),
        (None, None) => {
            fenetre::rester_eveille();
            let ecran = Fenetre::ouvrir(w!("Aria Bench"), !options.fenetre, true)?;
            mesurer(&options, &mut rapport, &mut Hote::nouveau(&ecran))
        }
    });
    match issue {
        Ok(true) => TERMINE.clone_into(&mut rapport.statut),
        Ok(false) => INTERROMPU.clone_into(&mut rapport.statut),
        Err(raison) => {
            ERREUR.clone_into(&mut rapport.statut);
            rapport.erreurs.push(raison);
        }
    }
    rapport
}

/// `Ok(false)` si l'utilisateur arrête avant la fin.
fn mesurer(options: &Options, rapport: &mut Rapport, hote: &mut Hote<'_>) -> Resultat<bool> {
    let ecran = hote.ecran;
    let (appareil, rendu) = match &mut hote.dessin {
        Some((appareil, rendu)) => (appareil, rendu),
        vide => {
            let mut appareil = Appareil::ouvrir(
                ecran.poignee,
                ecran.largeur,
                ecran.hauteur,
                &mut rapport.remarques,
            )?;
            let rendu = Rendu::nouveau(&mut appareil)?;
            let (appareil, rendu) = vide.insert((appareil, rendu));
            (appareil, rendu)
        }
    };
    rapport.carte = Some(appareil.carte.clone());
    let contexte = fenetre::contexte();
    let sur_batterie = contexte.alimentation == "batterie";
    if sur_batterie {
        rapport.remarques.push(
            "PC sur batterie : la carte est souvent bridée. Branche-le pour une vraie mesure.".to_owned(),
        );
    }
    if contexte.economie_energie {
        rapport.remarques.push(
            "Économiseur d'énergie de Windows actif : les performances peuvent être réduites.".to_owned(),
        );
    }
    rapport.remarques.push(format!(
        "Écran : {} × {}{}.",
        ecran.largeur,
        ecran.hauteur,
        if ecran.plein_ecran {
            ", plein écran"
        } else {
            ", fenêtre"
        }
    ));
    let frequence = contexte.frequence_ecran_hz;
    rapport.contexte = Some(contexte);

    let duree_passe = options.chauffe + options.duree;
    let passes = options.prereglages.len() * options.definitions.len();
    let total = duree_passe.as_secs_f64() * passes as f64;
    let mut faites = 0.0;

    for prereglage in &options.prereglages {
        for definition in &options.definitions {
            let (largeur, hauteur) = taille(*definition);
            rendu.configurer(appareil, *prereglage, largeur, hauteur)?;
            let mut controle = Verification::default();
            let mut temps = Temps::default();
            let depart = Instant::now();
            let mut precedent = Duration::ZERO;
            // La référence se prend à la fin de la chauffe : carte et pilote stabilisés.
            let mut prochain_controle = options.chauffe;
            let mut prochaine_reprise = Duration::ZERO;
            let mut arriere_plan = Duration::ZERO;
            let mut arretee = false;

            loop {
                if !ecran.traiter_les_messages() {
                    arretee = true;
                    break;
                }
                let ecoule = depart.elapsed();
                if ecoule >= duree_passe {
                    break;
                }
                if ecoule >= prochain_controle {
                    // Hors mesure : son temps n'est compté dans aucune image.
                    let image = rendu.image_de_controle(appareil)?;
                    controle.controler(image, || rendu.image_de_controle(appareil))?;
                    prochain_controle += INTERVALLE_DE_CONTROLE;
                    precedent = depart.elapsed();
                    continue;
                }
                let avancement = (faites + ecoule.as_secs_f64()) / total;
                rendu.dessiner(appareil, ecoule.as_secs_f32(), avancement as f32)?;

                let maintenant = depart.elapsed();
                let image = maintenant.saturating_sub(precedent);
                // Les premières secondes (montée en fréquence, caches) ne comptent pas.
                if ecoule >= options.chauffe {
                    temps.ajouter(image.as_secs_f64() * 1000.0);
                    if !ecran.devant() {
                        arriere_plan += image;
                    }
                } else if maintenant >= prochaine_reprise && !ecran.devant() {
                    // Pendant la chauffe seulement : ensuite, l'utilisateur garde la main sur ses fenêtres.
                    ecran.passer_devant();
                    prochaine_reprise = maintenant + Duration::from_secs(1);
                }
                precedent = maintenant;
            }

            let mesure = temps.resumer();
            let passe = Passe {
                qualite: prereglage.nom.to_owned(),
                definition: libelle(*definition),
                largeur,
                hauteur,
                mesure,
                verifications: controle.verifications,
                erreurs_calcul: controle.erreurs,
                pixels_differents: controle.pixels_differents_max,
                references_ajustees: controle.references_ajustees,
                arriere_plan_s: (arriere_plan.as_secs_f64() * 10.0).round() / 10.0,
                plafond: mesures::plafond(mesure.fps_median, frequence, sur_batterie),
            };
            if arretee {
                if passe.mesure.images > 0 {
                    rapport.resultats.push(passe);
                }
                return Ok(false);
            }
            commenter(&passe, &mut rapport.remarques);
            rapport.resultats.push(passe);
            faites += duree_passe.as_secs_f64();
        }
    }
    Ok(true)
}

/// Les remarques qu'appelle une passe.
fn commenter(passe: &Passe, remarques: &mut Vec<String>) {
    let ou = format!("{} {}", passe.qualite, passe.definition);
    if passe.references_ajustees > 0 {
        remarques.push(format!(
            "{ou} : image de référence mise à jour {} fois après contre-vérification (calcul du pilote différent mais stable, ce n'est pas une erreur).",
            passe.references_ajustees
        ));
    }
    if passe.erreurs_calcul > 0 {
        remarques.push(format!(
            "Erreurs de calcul en {ou} : {} vérification(s) sur {} (jusqu'à {} pixels différents). La carte n'est pas stable avec ce réglage.",
            passe.erreurs_calcul, passe.verifications, passe.pixels_differents
        ));
    }
    if passe.arriere_plan_s > 0.0 {
        remarques.push(format!(
            "Fenêtre du banc en arrière-plan pendant {} s de mesure : le pilote bride alors les FPS. Laisse le banc au premier plan.",
            passe.arriere_plan_s
        ));
    }
    if let Some(plafond) = &passe.plafond
        && !remarques.contains(plafond)
    {
        remarques.push(plafond.clone());
    }
}
