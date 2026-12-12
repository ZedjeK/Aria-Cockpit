//! La boucle de la courbe : un relevé par seconde, une décision, un envoi aux ventilateurs. Elle tourne dans un
//! processus à part (`--ventilation`) que l'appli lance : quand l'appli disparaît, même brutalement, son entrée se ferme
//! et la boucle rend les ventilateurs au pilote avant de s'arrêter. Ce module ne touche pas la carte : elle lui est
//! donnée par [`Ventilateurs`], ce qui permet de tout essayer sur un faux.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::courbe::{Commande, Controleur, Point, verifier};

/// Entre deux relevés.
pub const PAS: Duration = Duration::from_secs(1);
/// La demande de départ tient en quelques centaines d'octets.
pub const DEMANDE_MAX: usize = 4096;

/// Ce que la boucle attend de la carte.
pub trait Ventilateurs {
    /// La température du GPU en °C ; `None` si la lecture échoue.
    fn temperature(&mut self) -> Option<u32>;
    /// Impose une vitesse, en %, à tous les ventilateurs : ils passent en manuel.
    ///
    /// # Errors
    /// Le pilote refuse.
    fn imposer(&mut self, vitesse: u32) -> Result<(), String>;
    /// Rend la main au pilote, sur tous les ventilateurs, même si l'un d'eux refuse.
    ///
    /// # Errors
    /// Le pilote refuse pour au moins un ventilateur.
    fn rendre(&mut self) -> Result<(), String>;
}

/// Le premier message de l'appli : la courbe à tenir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Demande {
    pub courbe: Vec<Point>,
}

impl Demande {
    /// Lit la première ligne reçue ; elle vient d'un autre processus, donc elle est revérifiée.
    ///
    /// # Errors
    /// Ligne trop longue, illisible ou courbe incohérente.
    pub fn lire(ligne: &str) -> Result<Self, String> {
        if ligne.len() > DEMANDE_MAX {
            return Err("La demande de courbe est trop longue.".to_owned());
        }
        let demande: Self =
            serde_json::from_str(ligne).map_err(|_| "La demande de courbe est illisible.".to_owned())?;
        verifier(&demande.courbe)?;
        Ok(demande)
    }
}

/// Ce que la courbe fait à l'instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Releve {
    pub temperature: Option<u32>,
    /// La vitesse imposée en %, ou `None` quand le pilote a la main.
    pub imposee: Option<u32>,
}

/// Ce que le processus de la courbe écrit sur sa sortie, une ligne de JSON par message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Message {
    /// La carte est ouverte, les ventilateurs sont au pilote : la courbe commence.
    Pret {
        ventilateurs: u32,
        min: u32,
        max: u32,
    },
    Releve(Releve),
    /// La courbe s'est arrêtée ; `erreur` dit pourquoi si ce n'est pas la demande de l'appli. Les ventilateurs ont été
    /// rendus au pilote, ou la raison pour laquelle ils ne l'ont pas été est dans `erreur`.
    Fin {
        erreur: Option<String>,
    },
}

/// Un relevé : lecture, décision, envoi. À la première erreur, les ventilateurs sont rendus au pilote et l'erreur remonte.
///
/// # Errors
/// Le pilote refuse une vitesse ou le retour en automatique.
pub fn un_tour(controleur: &mut Controleur, ventilateurs: &mut dyn Ventilateurs) -> Result<Releve, String> {
    let temperature = ventilateurs.temperature();
    let envoi = match controleur.suivant(temperature) {
        Some(Commande::Imposer(vitesse)) => ventilateurs.imposer(vitesse),
        Some(Commande::Pilote) => ventilateurs.rendre(),
        None => Ok(()),
    };
    if let Err(mut message) = envoi {
        controleur.remettre();
        if let Err(encore) = ventilateurs.rendre() {
            message = format!("{message} {encore}");
        }
        return Err(message);
    }
    Ok(Releve {
        temperature,
        imposee: controleur.imposee(),
    })
}

/// Tient la courbe jusqu'à ce que `arret` se ferme ou qu'une erreur l'arrête, puis rend les ventilateurs au pilote.
/// `pret` est dit une fois les ventilateurs rendus au pilote, c'est-à-dire quand on sait que la carte obéit ; les
/// relevés partent ensuite par `dire`. Renvoie l'erreur qui a arrêté la courbe, s'il y en a une.
pub fn servir(
    controleur: &mut Controleur,
    ventilateurs: &mut dyn Ventilateurs,
    arret: &Receiver<()>,
    pas: Duration,
    pret: &Message,
    dire: &mut dyn FnMut(&Message),
) -> Option<String> {
    // Un état connu au départ : le pilote a la main. Une carte qui refuse (droits manquants) ne démarre pas.
    if let Err(erreur) = ventilateurs.rendre() {
        dire(&Message::Fin {
            erreur: Some(erreur.clone()),
        });
        return Some(erreur);
    }
    controleur.remettre();
    dire(pret);
    let erreur = loop {
        match un_tour(controleur, ventilateurs) {
            Ok(releve) => dire(&Message::Releve(releve)),
            // `un_tour` a déjà rendu les ventilateurs.
            Err(erreur) => break Some(erreur),
        }
        match arret.recv_timeout(pas) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                controleur.remettre();
                break ventilateurs.rendre().err();
            }
        }
    };
    dire(&Message::Fin {
        erreur: erreur.clone(),
    });
    erreur
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[derive(Default)]
    struct Faux {
        temperatures: Vec<Option<u32>>,
        lues: usize,
        envois: Vec<String>,
        refuse_imposer: bool,
        refuse_rendre: bool,
    }

    impl Ventilateurs for Faux {
        fn temperature(&mut self) -> Option<u32> {
            let t = self.temperatures.get(self.lues).copied().flatten();
            self.lues += 1;
            t
        }

        fn imposer(&mut self, vitesse: u32) -> Result<(), String> {
            if self.refuse_imposer {
                return Err("Ventilateur 1 : valeur refusée par le pilote.".to_owned());
            }
            self.envois.push(format!("{vitesse} %"));
            Ok(())
        }

        fn rendre(&mut self) -> Result<(), String> {
            self.envois.push("pilote".to_owned());
            if self.refuse_rendre {
                return Err("Retour au mode automatique impossible.".to_owned());
            }
            Ok(())
        }
    }

    const PRET: Message = Message::Pret {
        ventilateurs: 2,
        min: 30,
        max: 100,
    };

    fn courbe() -> Controleur {
        let points = [
            Point {
                temperature: 50,
                vitesse: 40,
            },
            Point {
                temperature: 70,
                vitesse: 60,
            },
            Point {
                temperature: 80,
                vitesse: 90,
            },
        ];
        Controleur::nouveau(&points, 30, 100).unwrap()
    }

    #[test]
    fn la_courbe_commence_par_rendre_la_main_et_finit_de_meme() {
        let mut faux = Faux {
            temperatures: vec![Some(40), Some(60), Some(60)],
            ..Faux::default()
        };
        let mut dits = Vec::new();
        // L'entrée est déjà fermée : l'appli a disparu après le premier relevé.
        let (envoyer, arret) = mpsc::channel::<()>();
        drop(envoyer);
        let erreur = servir(
            &mut courbe(),
            &mut faux,
            &arret,
            Duration::ZERO,
            &PRET,
            &mut |m| dits.push(m.clone()),
        );
        assert_eq!(erreur, None);
        // Retour au pilote au départ, un relevé, puis retour au pilote à la fermeture.
        assert_eq!(faux.envois, ["pilote", "pilote"]);
        assert_eq!(
            dits,
            [
                PRET,
                Message::Releve(Releve {
                    temperature: Some(40),
                    imposee: None
                }),
                Message::Fin { erreur: None },
            ]
        );
    }

    #[test]
    fn la_vitesse_suit_la_temperature_a_chaque_tour() {
        let mut faux = Faux {
            temperatures: vec![Some(40), Some(60), Some(75)],
            ..Faux::default()
        };
        let mut controleur = courbe();
        let vus: Vec<Releve> = (0..3)
            .map(|_| un_tour(&mut controleur, &mut faux).unwrap())
            .collect();
        assert_eq!(
            vus.iter().map(|r| r.imposee).collect::<Vec<_>>(),
            [None, Some(50), Some(75)]
        );
        assert_eq!(faux.envois, ["50 %", "75 %"]);
    }

    #[test]
    fn un_refus_du_pilote_arrete_la_courbe_et_rend_la_main() {
        let mut faux = Faux {
            temperatures: vec![Some(60)],
            refuse_imposer: true,
            ..Faux::default()
        };
        let erreur = un_tour(&mut courbe(), &mut faux).unwrap_err();
        assert!(erreur.contains("refusée par le pilote"), "{erreur}");
        assert_eq!(faux.envois, ["pilote"]);
    }

    #[test]
    fn un_retour_au_pilote_refuse_s_ajoute_a_l_erreur() {
        let mut faux = Faux {
            temperatures: vec![Some(60)],
            refuse_imposer: true,
            refuse_rendre: true,
            ..Faux::default()
        };
        let erreur = un_tour(&mut courbe(), &mut faux).unwrap_err();
        assert!(
            erreur.contains("refusée") && erreur.contains("automatique impossible"),
            "{erreur}"
        );
    }

    #[test]
    fn une_erreur_en_cours_de_route_finit_la_boucle_avec_son_message() {
        let mut faux = Faux {
            temperatures: vec![Some(60)],
            refuse_imposer: true,
            ..Faux::default()
        };
        let (_garde, arret) = mpsc::channel::<()>();
        let mut dits = Vec::new();
        let erreur = servir(
            &mut courbe(),
            &mut faux,
            &arret,
            Duration::from_secs(5),
            &PRET,
            &mut |m| dits.push(m.clone()),
        );
        assert!(erreur.is_some());
        assert!(matches!(dits.last(), Some(Message::Fin { erreur: Some(_) })));
    }

    #[test]
    fn des_ventilateurs_qui_ne_rendent_pas_la_main_ne_demarrent_pas() {
        let mut faux = Faux {
            refuse_rendre: true,
            ..Faux::default()
        };
        let (_garde, arret) = mpsc::channel::<()>();
        let mut dits = Vec::new();
        let erreur = servir(
            &mut courbe(),
            &mut faux,
            &arret,
            Duration::ZERO,
            &PRET,
            &mut |m| dits.push(m.clone()),
        );
        assert!(erreur.is_some());
        assert_eq!(faux.lues, 0);
        // « Prête » n'est jamais dit : l'appli ne montre pas une courbe en place que le pilote a refusée.
        assert!(
            dits.iter().all(|m| !matches!(m, Message::Pret { .. })),
            "{dits:?}"
        );
        assert!(matches!(dits.as_slice(), [Message::Fin { erreur: Some(_) }]));
    }

    #[test]
    fn la_demande_venue_de_l_autre_processus_est_reverifiee() {
        let bonne = r#"{"courbe":[{"TemperatureC":45,"Percent":35},{"TemperatureC":70,"Percent":70}]}"#;
        assert_eq!(Demande::lire(bonne).unwrap().courbe.len(), 2);
        let mauvaises = [
            "pas du json",
            r#"{"courbe":[{"TemperatureC":70,"Percent":70},{"TemperatureC":60,"Percent":80}]}"#,
            r#"{"courbe":[{"TemperatureC":45,"Percent":35}]}"#,
            r#"{"courbe":[{"TemperatureC":45,"Percent":35},{"TemperatureC":70,"Percent":300}]}"#,
        ];
        for ligne in mauvaises {
            assert!(Demande::lire(ligne).is_err(), "{ligne}");
        }
        assert!(Demande::lire(&"x".repeat(DEMANDE_MAX + 1)).is_err());
    }

    #[test]
    fn les_messages_font_l_aller_retour_en_une_ligne() {
        let messages = [
            Message::Pret {
                ventilateurs: 2,
                min: 30,
                max: 100,
            },
            Message::Releve(Releve {
                temperature: Some(61),
                imposee: Some(50),
            }),
            Message::Fin {
                erreur: Some("non".to_owned()),
            },
        ];
        for message in messages {
            let ligne = serde_json::to_string(&message).unwrap();
            assert!(!ligne.contains('\n'));
            assert_eq!(serde_json::from_str::<Message>(&ligne).unwrap(), message);
        }
    }
}
