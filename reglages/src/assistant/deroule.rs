//! Le déroulé de l'assistant : contrôles d'avant mesure, mesure de départ, paliers, mémoire, validation et choix final.
//! Il ne touche à rien lui-même : la carte, le banc d'essai, les fichiers et la personne passent par `Poste`.

use aria_pc::incidents::Incident;
use aria_pc::reglage_gpu::{EtatGpu, Identite, Limites};
use time::OffsetDateTime;

use super::banc::{
    Controle, Rapport, Stabilite, arguments_de_controle, arguments_de_rendu, definition_suivante,
};
use super::ecran::{Alerte, Avancement, Choix, Ecran, Tuile, Vue};
use super::equilibre::{Equilibre, note_de_profil};
use super::mesure::{ACTIF_MIN, Statistiques};
use super::paliers::{self, CRAN, Objectif, PAS_MEMOIRE, Recherche};
use super::rapport::{Chiffres, Etape, Moment, Passage, Verdict, ecart, nom_du_mode};
use super::verdict::{self, Avis};

const MESURE_S: u32 = 180;
const PALIER_S: u32 = 120;
const VALIDATION_S: u32 = 900;
/// Le temps de retrouver les erreurs injectées exprès.
const AUTO_CONTROLE_S: u32 = 20;
const CALCUL_S: u32 = 60;
/// Calcul puis mémoire vidéo : tout le jugement d'un palier mémoire.
const MEMOIRE_S: u32 = 120;
const REFERENCE_MEMOIRE_S: u32 = 60;
const CONTROLE_DE_VALIDATION_S: u32 = 120;
const TENSEURS_S: u32 = 60;
/// Quelques cycles complets entre repos et charge.
const TRANSITIONS_S: u32 = 120;
/// De plus que la durée relevée, pour que le banc couvre toute la mesure.
const MARGE_DU_RENDU_S: u32 = 5;

/// Une passe du banc d'essai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Passe {
    Controle {
        controle: Controle,
        secondes: u32,
        /// La bande passante mémoire à dépasser, en Go/s.
        precedent: Option<f64>,
    },
    Rendu {
        definition: u32,
        secondes: u32,
    },
}

impl Passe {
    /// La durée pendant laquelle la carte est relevée.
    #[must_use]
    pub fn secondes(&self) -> u32 {
        match self {
            Self::Controle { secondes, .. } | Self::Rendu { secondes, .. } => *secondes,
        }
    }

    /// Les options du banc pour cette passe.
    #[must_use]
    pub fn options(&self) -> Vec<String> {
        match *self {
            Self::Controle {
                controle,
                secondes,
                precedent,
            } => arguments_de_controle(controle, secondes, precedent),
            Self::Rendu { definition, secondes } => {
                arguments_de_rendu(definition, secondes + MARGE_DU_RENDU_S)
            }
        }
    }
}

/// Ce qu'une passe a donné.
#[derive(Debug, Clone, Default)]
pub struct Execution {
    pub rapport: Rapport,
    pub statistiques: Statistiques,
    /// Windows a noté un plantage du pilote pendant la passe.
    pub plantage: bool,
}

/// Un overclock de NVIDIA App, qui se superposerait aux réglages d'Aria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overclock {
    Aucun,
    Actif(String),
    /// La base de NVIDIA App ne se lit pas : on le dit et on continue.
    Illisible(String),
}

/// Ce que le déroulé attend du PC et de la personne.
pub trait Poste {
    /// Pose un réglage sur la carte.
    ///
    /// # Errors
    /// Le pilote ou la tâche de démarrage refuse.
    fn appliquer(&mut self, etat: EtatGpu) -> Result<(), String>;
    /// Lance une passe et relève la carte ; l'écran reste montré tout du long.
    fn executer(&mut self, passe: &Passe, ecran: Ecran) -> Execution;
    /// Montre l'écran et attend l'un de ses boutons.
    fn demander(&mut self, ecran: Ecran) -> Choix;
    /// La personne a demandé d'abandonner.
    fn abandon(&self) -> bool;
    fn overclock_nvidia(&mut self) -> Overclock;
    fn ouvrir_nvidia_app(&mut self);
    /// Les programmes qui gardent beaucoup de mémoire vidéo, « llama-server (10,5 Go) ».
    fn memoire_occupee(&mut self) -> Vec<String>;
    fn maintenant(&self) -> OffsetDateTime;
    /// Les incidents du pilote notés depuis `debut`.
    fn incidents_depuis(&mut self, debut: OffsetDateTime) -> Vec<Incident>;
    /// # Errors
    /// Le résultat ne s'écrit pas.
    fn garder_equilibre(&mut self, equilibre: &Equilibre) -> Result<(), String>;
    /// Écrit, ou réécrit, le rapport du passage.
    fn ecrire_rapport(&mut self, passage: &Passage);
    fn ouvrir_le_rapport(&mut self);
    /// Note le réglage d'avant, pour le proposer de nouveau si l'assistant ne va pas au bout.
    ///
    /// # Errors
    /// La marque ne s'écrit pas : l'assistant ne touche alors pas à la carte.
    fn marquer(&mut self, avant: EtatGpu) -> Result<(), String>;
    fn effacer_la_marque(&mut self);
    /// # Errors
    /// Le profil ne s'écrit pas.
    fn garder_profil(&mut self, etat: EtatGpu, note: &str) -> Result<String, String>;
}

/// Ce qu'on sait avant de commencer.
#[derive(Debug, Clone)]
pub struct Contexte {
    /// Les bornes prudentes : celles de la carte, resserrées par Aria.
    pub limites: Limites,
    pub identite: Identite,
    /// Le réglage de la carte au lancement : « Tout annuler » y revient.
    pub avant: EtatGpu,
    /// Un réglage posé par Aria est noté pour cette carte.
    pub reglage_d_aria: bool,
    /// Le résultat d'Équilibre de cette carte.
    pub equilibre: Option<Equilibre>,
    /// La définition du banc d'après l'écran.
    pub definition: u32,
    /// La tâche de démarrage peut être créée : l'exe est installé.
    pub demarrage_possible: bool,
}

/// Pourquoi le déroulé s'arrête avant son terme.
enum Arret {
    Abandon,
    Refus(String),
}

type Issue<T = ()> = Result<T, Arret>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nature {
    Depart,
    BaseDePerformance,
    Palier,
    Memoire,
    Validation,
}

/// Une mesure complète : ses passes réunies.
struct Mesure {
    rapport: Rapport,
    statistiques: Statistiques,
    plantage: bool,
    /// Jugée sur ses seuls contrôles, sans banc 3D.
    sans_rendu: bool,
    /// Pourquoi rien ne peut en être dit.
    non_jugee: Option<String>,
}

impl Mesure {
    fn instable(&self) -> bool {
        self.plantage || self.rapport.instable()
    }

    /// Les images par seconde du rendu ; un contrôle n'en a pas.
    fn images(&self) -> Option<f64> {
        (!self.sans_rendu)
            .then(|| self.rapport.passe().map(|p| p.fps_moyen))
            .flatten()
    }

    /// Sans rendu ni verdict : la mesure est à refaire.
    fn vide(&self) -> Option<String> {
        self.non_jugee.clone().or_else(|| {
            (self.rapport.passe().is_none() && !self.sans_rendu && !self.instable()).then(|| {
                self.rapport.erreurs.first().cloned().unwrap_or_else(|| {
                    "Le banc d'essai n'a pas donné de résultat : palier non jugé".to_owned()
                })
            })
        })
    }
}

/// La suite d'une série de paliers.
#[derive(PartialEq, Eq)]
enum Fin {
    Recherche,
    /// « Garder ce palier et terminer ».
    Garde,
}

fn titre_du_controle(s: &Stabilite) -> &'static str {
    if s.ecarts_calcul > 0 {
        "Calculs faux à pleine puissance"
    } else if s.ecarts_tenseurs > 0 {
        "Calculs faux sur les cœurs Tensor (IA locale)"
    } else if s.mots_faux_transitions > 0 || s.ecarts_calcul_transitions > 0 {
        "Instable quand la carte change d'état (repos, charge)"
    } else if s.mots_faux > 0 {
        "Mémoire vidéo relue fausse"
    } else {
        "Le pilote a lâché pendant le contrôle"
    }
}

fn definition_en_clair(definition: u32) -> String {
    if definition == 2160 {
        "4K".to_owned()
    } else {
        format!("{definition}p")
    }
}

struct Deroule<'a, P: Poste> {
    poste: &'a mut P,
    c: &'a Contexte,
    objectif: Objectif,
    debut: OffsetDateTime,
    depart: EtatGpu,
    stable: EtatGpu,
    recherche: Option<Recherche>,
    phase_memoire: bool,
    phase_watts: bool,
    validation: bool,
    valide: bool,
    /// Les contrôles de stabilité, écartés si leur auto-contrôle échoue.
    controles: bool,
    definition: u32,
    reference: Option<Statistiques>,
    reference_fps: Option<f64>,
    stable_stats: Option<Statistiques>,
    stable_fps: Option<f64>,
    stable_controle: Option<Stabilite>,
    equilibre: Option<Equilibre>,
    precedent: Option<Equilibre>,
    memoire_go_s: Option<f64>,
    /// Le résultat du palier précédent, rappelé pendant la mesure suivante.
    rappel: String,
    notes: Vec<String>,
    etapes: Vec<Etape>,
    avis: Option<Avis>,
    marque: bool,
    /// Les chiffres de la dernière mesure, pour l'étape qui la juge.
    chiffres: Chiffres,
    auto_controle_fait: bool,
    /// La carte a accepté au moins un réglage.
    a_ecrit: bool,
}

/// Mène l'assistant jusqu'au bout. La carte revient à son réglage d'avant en cas d'abandon ou de refus.
pub fn derouler<P: Poste>(poste: &mut P, contexte: &Contexte, objectif: Objectif) {
    let debut = poste.maintenant();
    let mut deroule = Deroule {
        poste,
        c: contexte,
        objectif,
        debut,
        depart: contexte.avant,
        stable: contexte.avant,
        recherche: None,
        phase_memoire: false,
        phase_watts: false,
        validation: false,
        valide: false,
        controles: false,
        definition: contexte.definition,
        reference: None,
        reference_fps: None,
        stable_stats: None,
        stable_fps: None,
        stable_controle: None,
        equilibre: contexte.equilibre.clone(),
        precedent: contexte.equilibre.clone(),
        memoire_go_s: None,
        rappel: String::new(),
        notes: Vec::new(),
        etapes: Vec::new(),
        avis: None,
        marque: false,
        chiffres: Chiffres::default(),
        auto_controle_fait: false,
        a_ecrit: false,
    };
    if !deroule.controler_avant() {
        return;
    }
    // La marque reste quand la carte n'a pas pu revenir à son réglage d'avant : elle sera proposée au prochain
    // lancement.
    let rendue = match deroule.parcourir() {
        Ok(()) => true,
        Err(Arret::Abandon) => deroule.abandonner(),
        Err(Arret::Refus(pourquoi)) => deroule.interrompre(&pourquoi),
    };
    if deroule.marque && rendue {
        deroule.poste.effacer_la_marque();
    }
}

impl<P: Poste> Deroule<'_, P> {
    /// Les contrôles d'avant mesure ; faux si la personne renonce. Rien n'a encore touché la carte.
    fn controler_avant(&mut self) -> bool {
        const TITRE: &str = "CONTRÔLE AVANT MESURE";
        loop {
            let quoi = match self.poste.overclock_nvidia() {
                Overclock::Aucun => break,
                Overclock::Illisible(pourquoi) => {
                    self.notes.push(format!(
                        "Overclock de NVIDIA App : vérification impossible ({pourquoi})."
                    ));
                    break;
                }
                Overclock::Actif(quoi) => quoi,
            };
            let ecran = Ecran::nouveau(Vue::Controle, TITRE, "L'overclock de NVIDIA App est actif")
                .detail(format!(
                    "{quoi}. Il se superpose aux réglages d'Aria et fausserait chaque palier. Dans NVIDIA App : \
                     Système → Performances → Réglage automatique : Désactivé, puis « Restaurer les valeurs par défaut ». \
                     Reviens ensuite ici et vérifie à nouveau."
                ))
                .boutons(&[Choix::OuvrirNvidia, Choix::Verifier, Choix::Continuer, Choix::Fermer]);
            match self.poste.demander(ecran) {
                Choix::OuvrirNvidia => self.poste.ouvrir_nvidia_app(),
                Choix::Verifier => {}
                Choix::Continuer => {
                    self.notes.push(
                        "Overclock de NVIDIA App laissé actif à ta demande : les mesures peuvent être faussées."
                            .to_owned(),
                    );
                    break;
                }
                _ => return false,
            }
        }
        loop {
            let occupants = self.poste.memoire_occupee();
            if occupants.is_empty() {
                return true;
            }
            let texte = if occupants.len() == 1 {
                "Un programme occupe la mémoire vidéo"
            } else {
                "Des programmes occupent la mémoire vidéo"
            };
            let ecran = Ecran::nouveau(Vue::Controle, TITRE, texte)
                .detail(format!(
                    "{}. Pendant l'assistant, la mémoire qu'ils gardent n'est pas testée, et s'ils travaillent (un LLM \
                     qui répond, un jeu en arrière-plan) ils faussent chaque mesure ; un réglage en cours d'essai peut \
                     aussi les faire planter. Ferme-les, puis vérifie à nouveau.",
                    occupants.join(", ")
                ))
                .boutons(&[Choix::Verifier, Choix::Continuer, Choix::Fermer]);
            match self.poste.demander(ecran) {
                Choix::Verifier => {}
                Choix::Continuer => {
                    self.notes.push(
                        "Mémoire vidéo laissée occupée à ta demande : le test mémoire est réduit, et les mesures \
                         peuvent être faussées."
                            .to_owned(),
                    );
                    return true;
                }
                _ => return false,
            }
        }
    }

    /// Une limite de puissance posée par un autre outil reviendra au démarrage.
    fn note_de_puissance(&self) -> Option<String> {
        let limites = &self.c.limites;
        let avant = self.c.avant.puissance_mw;
        let usine = limites.usine(avant).puissance_mw;
        let ecart_mw = avant.abs_diff(usine);
        (limites.puissance_reglable && !self.c.reglage_d_aria && ecart_mw >= usine / 50).then(|| {
            format!(
                "Limite de puissance trouvée à {} W au lieu de {} W d'usine, réglée par un autre outil (NVIDIA App, \
                 Afterburner…) : Aria pose ses propres valeurs pendant les mesures. Remets cet outil par défaut, sinon \
                 il reposera {} W au prochain démarrage.",
                avant / 1000,
                usine / 1000,
                avant / 1000
            )
        })
    }

    fn parcourir(&mut self) -> Issue {
        let note = self.note_de_puissance();
        self.notes.extend(note);
        self.rappel = self.notes.join("\n");
        let note = match self.objectif {
            Objectif::Equilibre | Objectif::Memoire => self.partir_d_equilibre()?,
            Objectif::Economie => self.partir_vers_l_economie()?,
            Objectif::Performance => self.partir_vers_la_performance()?,
        };
        self.terminer(note)
    }

    // ------------------------------------------------------------ Les trois départs

    fn partir_d_equilibre(&mut self) -> Issue<Option<String>> {
        // Mesure de départ aux valeurs d'usine, même si un autre outil a changé la limite de puissance.
        self.depart = EtatGpu {
            au_demarrage: false,
            ..self.c.limites.usine(self.c.avant.puissance_mw)
        };
        self.stable = self.depart;
        self.poser(self.depart)?;
        self.auto_controle()?;
        let mesure = loop {
            let mesure = self.mesurer(Nature::Depart)?;
            if let Some(pourquoi) = mesure.vide() {
                self.non_jugee(&mesure, &pourquoi, &[Choix::Refaire, Choix::ToutAnnuler])?;
                continue;
            }
            if mesure.rapport.erreurs_de_calcul() {
                let faits = self.faits(&mesure);
                self.noter(
                    Moment::Depart,
                    "Mesure de départ",
                    self.depart,
                    Verdict::Instable,
                    format!("erreurs de calcul dès les valeurs d'usine ; {faits}"),
                );
                let ecran = self.ecran_de_mesure(&mesure, "Erreurs de calcul dès les valeurs d'usine");
                self.demander(ecran.boutons(&[Choix::Refaire, Choix::ToutAnnuler]))?;
                continue;
            }
            if mesure.statistiques.concluante() && !mesure.instable() {
                break mesure;
            }
            let titre = if mesure.instable() {
                "Plantage détecté pendant la mesure de départ"
            } else {
                "Mesure non concluante : la carte n'a pas assez travaillé"
            };
            let ecran = self.ecran_de_mesure(&mesure, titre);
            self.demander(ecran.boutons(&[Choix::Refaire, Choix::ToutAnnuler]))?;
        };

        self.reference = Some(mesure.statistiques);
        self.reference_fps = mesure.images();
        let faits = self.faits(&mesure);
        self.noter(
            Moment::Depart,
            "Mesure de départ",
            self.depart,
            Verdict::Reference,
            faits,
        );
        self.stable_stats = Some(mesure.statistiques);
        self.stable_fps = mesure.images();

        // Plafond si la carte le permet (RTX 20 et plus récentes), sinon limite de puissance, sinon décalage seul.
        let limites = self.c.limites;
        let recherche = if let Some(plafond) = paliers::plafond_d_equilibre(&mesure.statistiques, &limites) {
            Recherche::equilibre(self.depart, &limites, plafond)
        } else if let Some(puissance) = paliers::puissance_d_equilibre(&mesure.statistiques, &limites)
            .filter(|_| !limites.plafond_possible)
        {
            Recherche::equilibre_par_puissance(self.depart, &limites, puissance)
        } else if !limites.plafond_possible && limites.decalage_coeur_possible() {
            Recherche::equilibre(self.depart, &limites, 0)
        } else {
            return Ok(Some(
                if limites.plafond_possible {
                    "Fréquence de la carte introuvable dans la mesure de départ : impossible de placer le plafond."
                } else {
                    "Cette carte ne permet ni plafond, ni limite de puissance, ni décalage réglables : Équilibre n'a \
                     rien à proposer."
                }
                .to_owned(),
            ));
        };
        self.recherche = Some(recherche);
        self.suivre_les_phases()
    }

    /// Le résultat d'Équilibre enregistré : le fichier est modifiable sans droits, il repasse par les bornes.
    fn reglage_d_equilibre(&mut self) -> Option<EtatGpu> {
        let equilibre = self.equilibre.as_ref()?;
        let reglage = EtatGpu {
            au_demarrage: false,
            ..equilibre.reglage()?
        };
        self.c.limites.permet(&reglage).ok()?;
        equilibre.bench_fps?;
        self.reference = Some(equilibre.baseline);
        // Comparables seulement à la définition où Équilibre a mesuré.
        // Une définition que le banc ne connaît pas (fichier retouché) est écartée avec ses FPS.
        let definition = equilibre
            .bench_definition
            .filter(|d| [1080, 1440, 2160].contains(d));
        self.definition = definition.unwrap_or(self.definition);
        self.reference_fps = equilibre.bench_fps.filter(|_| definition.is_some());
        Some(reglage)
    }

    fn equilibre_inutilisable(&mut self) -> Issue {
        let ecran = Ecran::nouveau(Vue::Termine, "ASSISTANT", "Refais d'abord Équilibre")
            .detail(
                "Son résultat enregistré manque, n'a pas été mesuré au banc d'essai, ou ne convient pas à cette carte.",
            )
            .boutons(&[Choix::Fermer]);
        self.poste.demander(ecran);
        Ok(())
    }

    fn partir_vers_l_economie(&mut self) -> Issue<Option<String>> {
        let Some(equilibre) = self.reglage_d_equilibre() else {
            self.equilibre_inutilisable()?;
            return Ok(Some(String::new()));
        };
        self.depart = equilibre;
        self.stable = equilibre;
        let recherche = Recherche::economie(equilibre, &self.c.limites);
        if recherche.finie() {
            return Ok(Some(
                "Le plafond d'Équilibre est déjà au plus bas proposé.".to_owned(),
            ));
        }
        self.recherche = Some(recherche);
        self.poser(self.depart)?;
        self.auto_controle()?;
        self.suivre_les_phases()
    }

    fn partir_vers_la_performance(&mut self) -> Issue<Option<String>> {
        let Some(equilibre) = self.reglage_d_equilibre() else {
            self.equilibre_inutilisable()?;
            return Ok(Some(String::new()));
        };
        self.depart = paliers::depart_de_performance(equilibre, &self.c.limites);
        self.stable = self.depart;
        self.poser(self.depart)?;
        self.auto_controle()?;
        loop {
            let mesure = self.mesurer(Nature::BaseDePerformance)?;
            if let Some(pourquoi) = mesure.vide() {
                self.non_jugee(&mesure, &pourquoi, &[Choix::Refaire, Choix::ToutAnnuler])?;
                continue;
            }
            if mesure.instable() {
                let raison = self.raison(&mesure);
                self.noter(
                    Moment::Depart,
                    "Réglage de base",
                    self.depart,
                    Verdict::Instable,
                    raison,
                );
                self.stable = equilibre;
                self.stable_stats = None;
                return Ok(Some(
                    "La courbe d'usine ne tient pas sans plafond à pleine puissance : Performance n'a rien à proposer \
                     (vérifie le refroidissement et l'alimentation de la carte). La carte revient au réglage \
                     d'Équilibre."
                        .to_owned(),
                ));
            }
            if mesure.statistiques.concluante() {
                let faits = self.faits(&mesure);
                self.noter(
                    Moment::Depart,
                    "Réglage de base",
                    self.depart,
                    Verdict::Stable,
                    faits,
                );
                self.rappel = format!(
                    "Réglage de base stable{}{}.",
                    verifie(&mesure),
                    self.note_d_images(&mesure)
                );
                self.retenir(&mesure);
                break;
            }
            let ecran = self.ecran_de_mesure(
                &mesure,
                "Mesure non concluante : la carte n'a pas assez travaillé",
            );
            self.demander(ecran.boutons(&[Choix::Refaire, Choix::ToutAnnuler]))?;
        }
        self.recherche = Some(Recherche::performance(equilibre, &self.c.limites));
        self.suivre_les_phases()
    }

    // ------------------------------------------------------------ Paliers et phases

    /// Les paliers, puis la mémoire ou les watts, puis la validation. Renvoie la phrase de fin, s'il y en a une.
    fn suivre_les_phases(&mut self) -> Issue<Option<String>> {
        loop {
            if self.paliers()? == Fin::Garde {
                if !self.phase_memoire {
                    self.garder_equilibre();
                }
                return Ok(None);
            }
            // Le réglage du cœur est gardé avant la mémoire : c'est lui qui sert de base aux autres modes.
            if !self.phase_memoire {
                self.garder_equilibre();
            }
            if !self.phase_memoire && self.objectif != Objectif::Economie {
                let recherche = Recherche::memoire(self.stable, &self.c.limites);
                if !recherche.finie()
                    && (self.objectif == Objectif::Equilibre || self.veut_tester_la_memoire()?)
                {
                    self.phase_memoire = true;
                    self.recherche = Some(recherche);
                    self.reference_memoire()?;
                    continue;
                }
            }
            if let Some(recherche) = self.watts_a_baisser() {
                if self.veut_baisser_les_watts()? {
                    self.phase_watts = true;
                    self.recherche = Some(recherche);
                    continue;
                }
                return Ok(None);
            }
            return if self.objectif == Objectif::Equilibre && !self.valide {
                self.valider().map(Some)
            } else {
                Ok(None)
            };
        }
    }

    fn paliers(&mut self) -> Issue<Fin> {
        while let Some(etat) = self
            .recherche
            .as_ref()
            .filter(|r| !r.finie())
            .map(Recherche::courant)
        {
            self.poser(etat)?;
            let nature = if self.phase_memoire {
                Nature::Memoire
            } else {
                Nature::Palier
            };
            let mesure = self.mesurer(nature)?;
            if self.juger(&mesure, etat)? == Fin::Garde {
                return Ok(Fin::Garde);
            }
        }
        // Le résultat gardé recule d'un cran s'il touchait un palier instable.
        if let Some(recherche) = &self.recherche {
            self.stable = recherche.sur();
        }
        self.poser(self.stable)?;
        Ok(Fin::Recherche)
    }

    fn juger(&mut self, mesure: &Mesure, essai: EtatGpu) -> Issue<Fin> {
        if let Some(pourquoi) = mesure.vide() {
            self.non_jugee(mesure, &pourquoi, &[Choix::Refaire, Choix::ToutAnnuler])?;
            return Ok(Fin::Recherche);
        }
        let economie = self.objectif == Objectif::Economie;
        let concluante = mesure.statistiques.concluante();
        if !economie {
            if mesure.instable() {
                self.rappel = format!(
                    "Palier précédent ({}) : instable ({}), pas plus fin.",
                    essai.decrire(),
                    raison_d_instabilite(mesure)
                );
                self.rejeter(mesure, Verdict::Instable);
                return Ok(Fin::Recherche);
            }
            if self.phase_memoire && mesure.rapport.pas_plus_rapide() {
                // Plus de fréquence sans plus de bande passante : la GDDR6X corrige des erreurs au lieu d'accélérer.
                let debit = debit_de(mesure).map_or_else(String::new, |d| format!(", {d:.0} Go/s"));
                self.rappel = format!(
                    "Palier précédent ({}) : pas plus rapide que le précédent{debit}, la mémoire corrige au lieu \
                     d'accélérer.",
                    essai.decrire()
                );
                self.rejeter(mesure, Verdict::PasPlusRapide);
                return Ok(Fin::Recherche);
            }
            if concluante || mesure.sans_rendu {
                self.rappel = format!(
                    "Palier précédent ({}) : stable{}{}.",
                    essai.decrire(),
                    verifie(mesure),
                    self.note_d_images(mesure)
                );
                self.accepter(mesure);
                return Ok(Fin::Recherche);
            }
        }
        let juge = economie && concluante && !mesure.instable();
        let titre = if mesure.instable() {
            match mesure
                .rapport
                .stabilite
                .as_ref()
                .filter(|_| mesure.rapport.controle_en_echec())
            {
                Some(s) => format!("{} pendant ce palier", titre_du_controle(s)),
                None if mesure.rapport.erreurs_de_calcul() => {
                    "Erreurs de calcul pendant ce palier".to_owned()
                }
                None => "Plantage détecté pendant ce palier".to_owned(),
            }
        } else if !concluante {
            "Mesure non concluante : la carte n'a pas assez travaillé".to_owned()
        } else {
            "Palier mesuré".to_owned()
        };
        let mut ecran = self.ecran_de_mesure(mesure, &titre);
        let choix = if juge {
            ecran.vue = Vue::Question;
            let perte = self.perte(mesure);
            ecran.detail =
                format!("{perte} Cette perte te paraît-elle acceptable pour continuer à baisser ?");
            vec![Choix::Oui, Choix::Non, Choix::GarderCePalier, Choix::ToutAnnuler]
        } else {
            vec![Choix::PlusPrudent, Choix::Refaire, Choix::ToutAnnuler]
        };
        match self.demander(ecran.boutons(&choix))? {
            Choix::Oui => self.accepter(mesure),
            Choix::Non | Choix::PlusPrudent => self.rejeter(mesure, Verdict::Instable),
            Choix::GarderCePalier => {
                let faits = self.faits(mesure);
                self.noter(self.moment(), &self.etape(), essai, Verdict::Garde, faits);
                self.stable = essai;
                self.retenir(mesure);
                return Ok(Fin::Garde);
            }
            _ => {}
        }
        Ok(Fin::Recherche)
    }

    /// Les chiffres du dernier réglage tenu, pour la fin.
    fn retenir(&mut self, mesure: &Mesure) {
        // Un palier jugé sans banc 3D garde la fréquence, les watts et les FPS du dernier palier rendu.
        if !mesure.sans_rendu {
            self.stable_stats = Some(mesure.statistiques);
            self.stable_fps = mesure.images();
        }
        self.stable_controle.clone_from(&mesure.rapport.stabilite);
    }

    fn accepter(&mut self, mesure: &Mesure) {
        let faits = self.faits(mesure);
        if let Some(essai) = self.recherche.as_ref().map(Recherche::courant) {
            self.noter(self.moment(), &self.etape(), essai, Verdict::Stable, faits);
        }
        if let Some(recherche) = &mut self.recherche {
            recherche.juger(true);
            self.stable = recherche.dernier_stable();
        }
        self.retenir(mesure);
        // Palier mémoire tenu : le suivant devra aller plus vite que lui.
        if self.phase_memoire {
            self.memoire_go_s = debit_de(mesure).or(self.memoire_go_s);
        }
    }

    fn rejeter(&mut self, mesure: &Mesure, verdict: Verdict) {
        let raison = self.raison(mesure);
        if let Some(essai) = self.recherche.as_ref().map(Recherche::courant) {
            self.noter(self.moment(), &self.etape(), essai, verdict, raison);
        }
        if let Some(recherche) = &mut self.recherche {
            recherche.juger(false);
        }
    }

    fn veut_tester_la_memoire(&mut self) -> Issue<bool> {
        let controle = if self.controles {
            "Chaque palier est jugé par 2 minutes de test de la mémoire vidéo (erreurs, et bande passante qui doit \
             monter), et le résultat garde un cran de marge. "
        } else {
            "Le résultat garde un cran de marge. "
        };
        let ecran = Ecran::nouveau(
            Vue::Question,
            "MÉMOIRE VIDÉO (FACULTATIF)",
            "Tester aussi la mémoire ?",
        )
        .detail(format!(
            "Réglage stable retenu : {}. Paliers de +250 MHz jusqu'à +1000 MHz. Gain modeste ; une mémoire trop \
             poussée peut afficher des artefacts ou devenir plus lente sans planter. {controle}Une IA locale ou un \
             rendu de calcul sollicitent la mémoire bien plus qu'un jeu : si tu en utilises, vérifie-les avec ce \
             réglage avant de le garder au démarrage.",
            self.stable.decrire()
        ))
        .boutons(&[Choix::Terminer, Choix::TesterMemoire, Choix::ToutAnnuler]);
        Ok(self.demander(ecran)? == Choix::TesterMemoire)
    }

    /// La mesure au réglage retenu, à défaut celle d'Équilibre.
    fn puissance_mesuree_mw(&self) -> Option<f64> {
        self.stable_stats
            .and_then(|s| s.puissance_moyenne)
            .or_else(|| self.equilibre.as_ref()?.result_stats?.puissance_moyenne)
            .map(|w| w * 1000.0)
    }

    /// Économie avec plafond : la limite de puissance peut baisser à son tour.
    fn watts_a_baisser(&self) -> Option<Recherche> {
        let limites = &self.c.limites;
        let propose = self.objectif == Objectif::Economie
            && !self.phase_watts
            && limites.puissance_reglable
            && limites.plafond_possible
            && self.stable.plafond_mhz != 0
            && i64::from(self.stable.puissance_mw) > i64::from(paliers::plancher_de_puissance(limites));
        propose
            .then(|| Recherche::economie_par_puissance(self.stable, limites, self.puissance_mesuree_mw()))
            .filter(|r| !r.finie())
    }

    fn veut_baisser_les_watts(&mut self) -> Issue<bool> {
        let consomme = self.puissance_mesuree_mw().map_or_else(String::new, |m| {
            format!(" À ce réglage, la carte consomme {:.0} W en moyenne.", m / 1000.0)
        });
        let plancher = paliers::plancher_de_puissance(&self.c.limites) / 1000;
        let ecran = Ecran::nouveau(
            Vue::Question,
            "LIMITE DE PUISSANCE (FACULTATIF)",
            "Baisser aussi les watts ?",
        )
        .detail(format!(
            "Plafond retenu : {}.{consomme} La limite de puissance peut baisser par paliers (environ 10 %, 5 % puis \
             5 W), sans descendre sous {plancher} W. Le plafond garde une fréquence régulière ; une limite de watts \
             garantit en plus une consommation maximale, donc un maximum de chaleur et de bruit, même dans les scènes \
             les plus lourdes. Chaque palier se mesure comme les précédents, et c'est toi qui juges la perte.",
            self.stable.decrire()
        ))
        .boutons(&[Choix::Terminer, Choix::BaisserLesWatts, Choix::ToutAnnuler]);
        Ok(self.demander(ecran)? == Choix::BaisserLesWatts)
    }

    // ------------------------------------------------------------ Validation

    /// 15 minutes sur le réglage retenu ; un échec recule d'un cran. Renvoie la phrase de fin.
    fn valider(&mut self) -> Issue<String> {
        self.validation = true;
        loop {
            self.poser(self.stable)?;
            let mesure = self.mesurer(Nature::Validation)?;
            if let Some(pourquoi) = mesure.vide() {
                self.non_jugee(&mesure, &pourquoi, &[Choix::Refaire, Choix::ToutAnnuler])?;
                continue;
            }
            if mesure.instable() {
                let raison = self.raison(&mesure);
                self.noter(
                    Moment::Validation,
                    "Validation 15 min",
                    self.stable,
                    Verdict::Instable,
                    raison,
                );
                let note = self.reculer(&mesure);
                self.validation = false;
                return Ok(note);
            }
            if mesure.statistiques.concluante() {
                let faits = self.faits(&mesure);
                self.noter(
                    Moment::Validation,
                    "Validation 15 min",
                    self.stable,
                    Verdict::Stable,
                    faits,
                );
                self.validation = false;
                self.valide = true;
                // 15 minutes sur le réglage retenu : plus fiable que le dernier palier, pris avant le recul.
                self.retenir(&mesure);
                self.garder_equilibre();
                return Ok(format!(
                    "Validé : 15 minutes sans plantage ni artefact. Réglage retenu : {}.",
                    self.stable.decrire()
                ));
            }
            let ecran = self.ecran_de_mesure(
                &mesure,
                "Mesure non concluante : la carte n'a pas assez travaillé",
            );
            self.demander(ecran.boutons(&[Choix::Refaire, Choix::ToutAnnuler]))?;
        }
    }

    /// Un cran de moins : 15 MHz de décalage, ou la mémoire si c'est elle qui a relu faux ; pour Économie, retour au
    /// réglage d'Équilibre.
    fn reculer(&mut self, mesure: &Mesure) -> String {
        let precedent = self.stable;
        let memoire_fausse = mesure
            .rapport
            .stabilite
            .as_ref()
            .is_some_and(|s| s.mots_faux > 0 && s.ecarts_calcul == 0);
        let equilibre = self
            .equilibre
            .as_ref()
            .and_then(Equilibre::reglage)
            .filter(|e| self.objectif == Objectif::Economie && self.c.limites.permet(e).is_ok());
        self.stable = if let Some(e) = equilibre {
            EtatGpu {
                au_demarrage: false,
                ..e
            }
        } else if memoire_fausse && self.stable.decalage_memoire >= PAS_MEMOIRE {
            EtatGpu {
                decalage_memoire: self.stable.decalage_memoire - PAS_MEMOIRE,
                ..self.stable
            }
        } else if self.stable.decalage_coeur.saturating_sub(CRAN) >= self.depart.decalage_coeur {
            EtatGpu {
                decalage_coeur: self.stable.decalage_coeur - CRAN,
                ..self.stable
            }
        } else {
            self.depart
        };
        self.stable_stats = None;
        self.stable_fps = None;
        self.stable_controle = None;
        self.garder_equilibre();
        if precedent.meme_reglage(&self.stable) {
            "Problème pendant la validation, et plus de marge pour reculer : la carte revient à son réglage de départ."
                .to_owned()
        } else {
            format!(
                "Problème pendant la validation : réglage reculé à {}. Relance la validation pour en être sûr.",
                self.stable.decrire()
            )
        }
    }

    // ------------------------------------------------------------ Mesures

    /// Où en est le parcours, pour la frise de la page.
    fn avancement(&self, vue: Vue) -> Avancement {
        if vue == Vue::Termine {
            Avancement::Fin
        } else if self.validation {
            Avancement::Validation
        } else if self.phase_memoire {
            Avancement::Memoire
        } else if self.recherche.is_some() {
            Avancement::Paliers
        } else if self.auto_controle_fait {
            Avancement::Depart
        } else {
            Avancement::Controles
        }
    }

    /// Ajoute à un écran le parcours et les résultats déjà jugés.
    fn habiller(&self, mut ecran: Ecran) -> Ecran {
        ecran.mode = nom_du_mode(self.objectif);
        ecran.avancement = self.avancement(ecran.vue);
        ecran.resultats = self.etapes.iter().filter_map(Etape::ligne).collect();
        ecran.notes.clone_from(&self.notes);
        ecran
    }

    fn executer(&mut self, passe: Passe, ecran: Ecran) -> Issue<Execution> {
        if self.poste.abandon() {
            return Err(Arret::Abandon);
        }
        let ecran = self.habiller(ecran);
        let execution = self.poste.executer(&passe, ecran);
        if self.poste.abandon() {
            return Err(Arret::Abandon);
        }
        Ok(execution)
    }

    fn ecran_en_cours(&self, titre: &str, texte: &str, instruction: &str) -> Ecran {
        let detail = if self.rappel.is_empty() {
            instruction.to_owned()
        } else {
            format!("{}\n{instruction}", self.rappel)
        };
        let mut ecran = Ecran::nouveau(Vue::Mesure, titre, texte)
            .detail(detail)
            .boutons(&[Choix::ToutAnnuler]);
        ecran.reglage = self.en_place().decrire();
        ecran
    }

    fn controle(
        &mut self,
        controle: Controle,
        secondes: u32,
        precedent: Option<f64>,
        titre: &str,
        reglage: &str,
    ) -> Issue<Execution> {
        let quoi = match controle {
            Controle::Memoire => {
                "Calcul à pleine puissance, puis toute la mémoire libre écrite et relue, avec sa bande passante."
            }
            Controle::Tenseurs => "Calcul sur les cœurs Tensor, chaque résultat comparé au calcul exact.",
            Controle::Transitions => {
                "La carte passe du repos à des rafales de calcul. Ne touche à rien : le repos compte."
            }
            Controle::Calcul => {
                "La carte à pleine puissance, chaque résultat vérifié, comme sous une IA locale."
            }
            Controle::AutoControle => {
                "Des erreurs de calcul et de mémoire sont injectées exprès : le test doit toutes les retrouver."
            }
        };
        let mut ecran = self.ecran_en_cours(
            titre,
            "Contrôle de stabilité",
            &format!("{reglage}. {quoi} Petite fenêtre, {secondes} s."),
        );
        quoi.clone_into(&mut ecran.phrase);
        self.executer(
            Passe::Controle {
                controle,
                secondes,
                precedent,
            },
            ecran,
        )
    }

    /// Sans auto-contrôle réussi, les verdicts des contrôles ne valent rien : le rendu seul juge, et c'est dit.
    fn auto_controle(&mut self) -> Issue {
        let reglage = format!("Réglage de départ en place ({})", self.depart.decrire());
        let execution = self.controle(
            Controle::AutoControle,
            AUTO_CONTROLE_S,
            None,
            "AUTO-CONTRÔLE",
            &reglage,
        )?;
        self.controles = execution.rapport.auto_controle_reussi();
        let detail = if self.controles {
            "réussi : les erreurs injectées exprès ont toutes été retrouvées".to_owned()
        } else {
            let pourquoi = if execution.rapport.interrompu() {
                "auto-contrôle arrêté".to_owned()
            } else {
                execution
                    .rapport
                    .stabilite
                    .as_ref()
                    .and_then(|s| s.raisons.first())
                    .or_else(|| execution.rapport.erreurs.first())
                    .cloned()
                    .unwrap_or_else(|| "résultat illisible".to_owned())
            };
            let note = format!(
                "Contrôles de calcul et de mémoire indisponibles ({pourquoi}) : verdict sur le seul rendu 3D."
            );
            self.rappel = if self.rappel.is_empty() {
                note.clone()
            } else {
                format!("{}\n{note}", self.rappel)
            };
            self.notes.push(note);
            format!("échoué ({pourquoi}) : verdicts sur le seul rendu 3D")
        };
        self.noter(
            Moment::Controle,
            "Auto-contrôle des tests",
            self.depart,
            Verdict::Info,
            detail,
        );
        self.auto_controle_fait = true;
        Ok(())
    }

    /// La bande passante au réglage retenu : le premier palier mémoire devra déjà la dépasser.
    fn reference_memoire(&mut self) -> Issue {
        if !self.controles {
            return Ok(());
        }
        let occupants = self.poste.memoire_occupee();
        let reglage = format!("Réglage retenu en place ({})", self.stable.decrire());
        let execution = self.controle(
            Controle::Memoire,
            REFERENCE_MEMOIRE_S,
            None,
            "MÉMOIRE · RÉFÉRENCE",
            &reglage,
        )?;
        let rapport = execution.rapport;
        let controle = rapport.stabilite.clone().filter(|s| s.passes > 0);
        let debit = controle
            .as_ref()
            .and_then(|s| s.bande_passante_lecture_mediane_go_s);
        let detail = match (debit, &controle) {
            (Some(d), Some(s)) => format!("{d:.0} Go/s en lecture, {} mot(s) faux", s.mots_faux),
            _ => rapport
                .erreurs
                .first()
                .cloned()
                .unwrap_or_else(|| "indisponible".to_owned()),
        };
        self.chiffres = Chiffres {
            debit,
            ..Chiffres::default()
        };
        self.noter(
            Moment::Controle,
            "Référence mémoire",
            self.stable,
            Verdict::Reference,
            detail,
        );
        self.memoire_go_s = debit.filter(|_| rapport.termine() && !rapport.instable());
        self.rappel = match (self.memoire_go_s, &controle) {
            (Some(d), _) => format!("Référence mémoire : {d:.0} Go/s au réglage retenu."),
            (None, Some(s)) if rapport.instable() => format!(
                "Référence mémoire : {} dès le réglage retenu ; la validation tranchera.",
                titre_du_controle(s).to_lowercase()
            ),
            _ => "Référence mémoire indisponible : le premier palier ne sera pas comparé.".to_owned(),
        };
        if !occupants.is_empty() {
            let note = format!(
                "Mémoire vidéo occupée par {} pendant les paliers mémoire : ils n'en testent qu'une partie.",
                occupants.join(", ")
            );
            self.rappel = format!("{}\n{note}", self.rappel);
            self.notes.push(note);
        }
        Ok(())
    }

    /// Les contrôles d'une mesure, dans l'ordre ; ceux d'une validation passent après le rendu.
    fn controles_prevus(&self, nature: Nature) -> Vec<(Controle, u32)> {
        if !self.controles {
            return Vec::new();
        }
        match nature {
            Nature::Depart => Vec::new(),
            Nature::BaseDePerformance | Nature::Palier => vec![(Controle::Calcul, CALCUL_S)],
            Nature::Memoire => vec![(Controle::Memoire, MEMOIRE_S)],
            Nature::Validation => {
                let mut prevus = Vec::new();
                // Cœurs Tensor des cartes RTX, ce que sollicite une IA locale.
                if self.c.identite.nom.contains("RTX") {
                    prevus.push((Controle::Tenseurs, TENSEURS_S));
                }
                prevus.push((Controle::Transitions, TRANSITIONS_S));
                prevus.push((Controle::Calcul, CONTROLE_DE_VALIDATION_S));
                if self.stable.decalage_memoire > 0 {
                    prevus.push((Controle::Memoire, CONTROLE_DE_VALIDATION_S));
                }
                prevus
            }
        }
    }

    fn passer_les_controles(&mut self, nature: Nature, titre: &str, reglage: &str) -> Issue<Vec<Execution>> {
        let mut passes = Vec::new();
        for (controle, secondes) in self.controles_prevus(nature) {
            let precedent = self
                .memoire_go_s
                .filter(|_| controle == Controle::Memoire && nature == Nature::Memoire);
            let execution = self.controle(controle, secondes, precedent, titre, reglage)?;
            self.noter_les_controles_de_validation(controle, &execution.rapport);
            let fini = !execution.rapport.termine() || execution.rapport.instable() || execution.plantage;
            passes.push(execution);
            if fini {
                break;
            }
        }
        Ok(passes)
    }

    /// Ce que les contrôles des cœurs Tensor et des transitions laissent au rapport.
    fn noter_les_controles_de_validation(&mut self, controle: Controle, rapport: &Rapport) {
        let Some(s) = rapport.stabilite.clone() else {
            return;
        };
        let verdict = |faux: u64| {
            if faux == 0 {
                Verdict::Info
            } else {
                Verdict::Instable
            }
        };
        match controle {
            Controle::Tenseurs => {
                if let Some(pourquoi) = &s.tenseurs_non_testes {
                    self.notes.push(format!("Cœurs Tensor non testés : {pourquoi}"));
                } else if s.executions_tenseurs > 0 {
                    let debit = s
                        .debit_tenseurs_tops
                        .map_or_else(String::new, |t| format!(", {t:.0} TOPS"));
                    let detail = format!(
                        "{} exécutions INT8 vérifiées, {} résultat(s) faux{debit}",
                        s.executions_tenseurs, s.ecarts_tenseurs
                    );
                    self.noter(
                        Moment::Controle,
                        "Cœurs Tensor",
                        self.stable,
                        verdict(s.ecarts_tenseurs),
                        detail,
                    );
                }
            }
            Controle::Transitions => {
                let etats = match (&s.plage_coeur_mhz, &s.plage_memoire_mhz, s.changements_etat) {
                    (Some(coeur), Some(memoire), Some(changements)) if !s.etats_observes.is_empty() => {
                        format!(
                            ", états {}, cœur {coeur} MHz, mémoire {memoire} MHz, {changements} changement(s)",
                            s.etats_observes.join("/")
                        )
                    }
                    _ => ", états de la carte non relevés".to_owned(),
                };
                let detail = format!(
                    "{} cycle(s), {} mot(s) de mémoire faux, {} écart(s) de calcul{etats}",
                    s.cycles_transitions, s.mots_faux_transitions, s.ecarts_calcul_transitions
                );
                let faux = s
                    .mots_faux_transitions
                    .saturating_add(s.ecarts_calcul_transitions);
                self.noter(
                    Moment::Controle,
                    "Transitions",
                    self.stable,
                    verdict(faux),
                    detail,
                );
                self.notes.extend(
                    s.avertissements
                        .iter()
                        .filter(|a| a.starts_with("Transitions"))
                        .cloned(),
                );
            }
            _ => {}
        }
    }

    fn en_place(&self) -> EtatGpu {
        if self.validation {
            return self.stable;
        }
        self.recherche
            .as_ref()
            .filter(|r| !r.finie())
            .map_or(self.depart, Recherche::courant)
    }

    fn titre_de_la_mesure(&self, nature: Nature) -> String {
        if nature == Nature::Validation {
            return "VALIDATION · 15 MINUTES".to_owned();
        }
        match &self.recherche {
            Some(r) if !r.finie() => {
                let phase = if self.phase_watts {
                    "WATTS · "
                } else if self.phase_memoire {
                    "MÉMOIRE · "
                } else {
                    ""
                };
                format!("{phase}PALIER {} · {}", r.essayes() + 1, r.nom_de_l_etape())
            }
            _ if nature == Nature::Depart => "MESURE DE DÉPART".to_owned(),
            _ => "PERFORMANCE · RÉGLAGE DE BASE".to_owned(),
        }
    }

    /// Une mesure complète : contrôles d'abord (le juge le plus sévère rejette un palier en une minute), puis le banc
    /// 3D ; pour la validation, l'inverse, afin de contrôler une carte bien chaude.
    fn mesurer(&mut self, nature: Nature) -> Issue<Mesure> {
        self.chiffres = Chiffres::default();
        let mesure = self.passer(nature)?;
        let s = mesure.statistiques;
        self.chiffres = Chiffres {
            fps: mesure.images(),
            debit: debit_de(&mesure),
            watts: s.puissance_moyenne.filter(|_| s.concluante()),
            temperature: (s.temperature_max > 0).then_some(s.temperature_max),
        };
        Ok(mesure)
    }

    fn passer(&mut self, nature: Nature) -> Issue<Mesure> {
        loop {
            let titre = self.titre_de_la_mesure(nature);
            let en_place = self.en_place();
            let reglage = match nature {
                Nature::Depart => "Valeurs d'usine en place",
                Nature::BaseDePerformance => "Réglage de base en place",
                Nature::Validation => "Réglage retenu en place",
                Nature::Palier | Nature::Memoire => "Palier en place",
            };
            let reglage = format!("{reglage} ({})", en_place.decrire());

            let mut avant = if nature == Nature::Validation {
                Vec::new()
            } else {
                self.passer_les_controles(nature, &titre, &reglage)?
            };
            if !avant.is_empty() {
                let arrete = coupe(&avant);
                let reunis = reunir(Rapport::termine_vide(), &avant);
                let instable = reunis.instable() || avant.iter().any(|e| e.plantage);
                // La mémoire se juge à son test seul ; un contrôle raté ou coupé rend le banc 3D inutile.
                if nature == Nature::Memoire || instable || arrete.is_some() {
                    let dernier = avant.pop().unwrap_or_default();
                    return Ok(Mesure {
                        rapport: reunis,
                        statistiques: dernier.statistiques,
                        plantage: dernier.plantage,
                        sans_rendu: true,
                        non_jugee: arrete.filter(|_| !instable),
                    });
                }
            }

            let secondes = match nature {
                Nature::Validation => VALIDATION_S,
                Nature::Palier => PALIER_S,
                _ => MESURE_S,
            };
            let minutes = secondes / 60;
            let mut ecran = self.ecran_en_cours(
                &titre,
                &format!("Banc d'essai · Ultra · {}", definition_en_clair(self.definition)),
                &format!(
                    "{reglage}. Le banc d'essai tourne en plein écran pendant {minutes} minutes, puis se ferme seul : \
                     laisse le PC travailler. Échap l'arrête."
                ),
            );
            "Le banc d'essai prend tout l'écran puis se ferme seul. Échap l'arrête."
                .clone_into(&mut ecran.phrase);
            let passe = Passe::Rendu {
                definition: self.definition,
                secondes,
            };
            let rendu = self.executer(passe, ecran)?;
            let mut mesure = Mesure {
                rapport: rendu.rapport,
                statistiques: rendu.statistiques,
                plantage: rendu.plantage || avant.iter().any(|e| e.plantage),
                sans_rendu: false,
                non_jugee: None,
            };
            let images_medianes = mesure.rapport.passe().map_or(0.0, |p| p.fps_median);
            // Banc passé en arrière-plan : le pilote l'a bridé. Rien n'est jugé, contrôles compris.
            if mesure.rapport.mesure_en_arriere_plan() {
                let secondes = mesure.rapport.passe().map_or(0.0, |p| p.arriere_plan_s);
                mesure.non_jugee = Some(format!(
                    "Mesure faussée : le banc d'essai est resté {secondes:.0} s en arrière-plan et le pilote l'a bridé. \
                     Laisse-le au premier plan, écran allumé, puis recommence."
                ));
                return Ok(mesure);
            }
            let plafonne = mesure.rapport.passe().is_some_and(|p| p.plafond.is_some());
            if plafonne
                && !mesure.instable()
                && let Some(suivante) = definition_suivante(self.definition)
            {
                // Images bridées par une limite : on charge davantage la carte et on refait la mesure.
                self.definition = suivante;
                self.reference_fps = None;
                let en_clair = definition_en_clair(suivante);
                self.rappel = format!(
                    "FPS plafonnés par une limite d'images : mesure refaite en {en_clair} pour charger la carte à fond."
                );
                self.noter(
                    self.moment(),
                    &self.etape(),
                    en_place,
                    Verdict::NonJuge,
                    format!("FPS plafonnés à {images_medianes:.0} par une limite d'images : mesure refaite en {en_clair}"),
                );
                self.poser(en_place)?;
                continue;
            }
            if mesure
                .rapport
                .plafonne_sans_charge(mesure.statistiques.charge_moyenne)
            {
                mesure.non_jugee = Some(format!(
                    "Mesure faussée : FPS bloqués à {images_medianes:.0} par une limite, carte chargée à {:.0} % \
                     seulement. Vérifie qu'aucune limite d'images ne vise Aria Cockpit, puis recommence.",
                    mesure.statistiques.charge_moyenne
                ));
                return Ok(mesure);
            }
            if nature == Nature::Validation && !mesure.instable() && mesure.rapport.passe().is_some() {
                let apres = self.passer_les_controles(nature, &titre, &reglage)?;
                mesure.non_jugee = coupe(&apres);
                mesure.plantage = mesure.plantage || apres.iter().any(|e| e.plantage);
                mesure.rapport = reunir(mesure.rapport, &apres);
                if mesure.instable() {
                    mesure.non_jugee = None;
                }
            } else if !avant.is_empty() {
                mesure.rapport = reunir(mesure.rapport, &avant);
            }
            return Ok(mesure);
        }
    }

    // ------------------------------------------------------------ Textes

    fn moment(&self) -> Moment {
        if self.validation {
            Moment::Validation
        } else if self.recherche.as_ref().is_none_or(Recherche::finie) {
            Moment::Depart
        } else if self.phase_watts {
            Moment::Watts
        } else if self.phase_memoire {
            Moment::Memoire
        } else {
            Moment::Recherche
        }
    }

    /// « Palier 3 », « Mémoire, palier 2 » : à lire avant que la recherche passe au palier suivant.
    fn etape(&self) -> String {
        if self.validation {
            return "Validation 15 min".to_owned();
        }
        match &self.recherche {
            Some(r) if !r.finie() => {
                let nom = if self.phase_watts {
                    "Watts, palier"
                } else if self.phase_memoire {
                    "Mémoire, palier"
                } else {
                    "Palier"
                };
                format!("{nom} {}", r.essayes() + 1)
            }
            _ if self.reference.is_none() => "Mesure de départ".to_owned(),
            _ => "Réglage de base".to_owned(),
        }
    }

    fn noter(&mut self, moment: Moment, libelle: &str, reglage: EtatGpu, verdict: Verdict, detail: String) {
        self.etapes.push(Etape {
            le: self.poste.maintenant(),
            moment,
            libelle: libelle.to_owned(),
            reglage: EtatGpu {
                au_demarrage: false,
                ..reglage
            },
            verdict,
            detail,
            chiffres: if verdict == Verdict::Info {
                Chiffres::default()
            } else {
                self.chiffres
            },
        });
    }

    /// « 104,8 FPS, 2675 MHz, 304 W, 72 °C max, calcul : 0 écart(s) sur 4976 ».
    fn faits(&self, mesure: &Mesure) -> String {
        let mut parts = Vec::new();
        if let Some(p) = mesure.rapport.passe().filter(|_| !mesure.sans_rendu) {
            let mut images = format!("{:.1} FPS", p.fps_moyen).replace('.', ",");
            if p.erreurs_calcul > 0 {
                images = format!(
                    "{images}, {} image(s) fausse(s) sur {}",
                    p.erreurs_calcul, p.verifications
                );
            }
            parts.push(images);
        }
        let s = mesure.statistiques;
        if s.concluante() {
            parts.push(format!("{:.0} MHz", s.frequence_moyenne));
            if let Some(w) = s.puissance_moyenne {
                parts.push(format!("{w:.0} W"));
            }
            parts.push(format!("{} °C max", s.temperature_max));
        }
        if let Some(c) = &mesure.rapport.stabilite {
            if c.executions_calcul > 0 {
                parts.push(format!(
                    "calcul : {} écart(s) sur {}",
                    c.ecarts_calcul, c.executions_calcul
                ));
            }
            if c.passes > 0 {
                let debit = debit_de(mesure).map_or_else(String::new, |d| format!(", {d:.0} Go/s"));
                parts.push(format!("mémoire : {} mot(s) faux{debit}", c.mots_faux));
            }
        }
        if mesure.rapport.pilote_lache() {
            parts.push(
                mesure
                    .rapport
                    .erreurs
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "le pilote a lâché".to_owned()),
            );
        }
        parts.join(", ")
    }

    /// Pourquoi un palier est rejeté : ce qu'ont vu les contrôles, Windows ou la personne.
    fn raison(&self, mesure: &Mesure) -> String {
        let pourquoi = if mesure.rapport.instable() {
            raison_d_instabilite(mesure)
        } else if self.phase_memoire && mesure.rapport.pas_plus_rapide() {
            "la mémoire corrige ses erreurs au lieu d'accélérer".to_owned()
        } else if mesure.plantage {
            "plantage noté par Windows".to_owned()
        } else if !mesure.statistiques.concluante() {
            "mesure non concluante, palier abandonné".to_owned()
        } else if self.objectif == Objectif::Economie {
            "perte jugée trop grande".to_owned()
        } else {
            "problème vu à l'écran (ton verdict)".to_owned()
        };
        let faits = self.faits(mesure);
        if faits.is_empty() {
            pourquoi
        } else {
            format!("{pourquoi} ; {faits}")
        }
    }

    /// « , 142 FPS (-1 %) » d'après la mesure de départ.
    fn note_d_images(&self, mesure: &Mesure) -> String {
        let Some(images) = mesure.images() else {
            return String::new();
        };
        match self.reference_fps.filter(|b| *b > 0.0) {
            Some(base) => format!(", {images:.0} FPS ({} %)", signe((images - base) / base * 100.0)),
            None => format!(", {images:.0} FPS"),
        }
    }

    /// « FPS -3 %, fréquence -4 %, -45 W, -6 °C par rapport au départ. »
    fn perte(&self, mesure: &Mesure) -> String {
        let Some(base) = self.reference else {
            return String::new();
        };
        let s = mesure.statistiques;
        let part = |a: f64, b: f64| if b > 0.0 { (a - b) / b * 100.0 } else { 0.0 };
        let mut parts = Vec::new();
        if let Some((images, avant)) = mesure.images().zip(self.reference_fps) {
            parts.push(format!("FPS {} %", signe(part(images, avant))));
        }
        parts.push(format!(
            "fréquence {} %",
            signe(part(s.frequence_moyenne, base.frequence_moyenne))
        ));
        if let Some((w, avant)) = s.puissance_moyenne.zip(base.puissance_moyenne) {
            parts.push(ecart(w, avant, "W"));
        }
        parts.push(ecart(
            f64::from(s.temperature_max),
            f64::from(base.temperature_max),
            "°C",
        ));
        format!("{} par rapport au départ.", parts.join(", "))
    }

    /// Chiffres clés d'une mesure, avec ceux du départ pour comparer.
    fn tuiles(
        &self,
        s: Statistiques,
        base: Option<Statistiques>,
        images: Option<f64>,
        controle: Option<&Stabilite>,
    ) -> Vec<Tuile> {
        let tuile = |titre, valeur: String, unite, note: String| Tuile {
            titre,
            valeur,
            unite,
            note,
        };
        // Non concluante : le temps de travail, pour savoir si la mesure a tourné ou si la carte n'était pas chargée.
        if !s.concluante() {
            return vec![tuile(
                "SECONDES ACTIVES",
                s.secondes_actives.to_string(),
                "s",
                format!("sur {} s mesurées, {ACTIF_MIN} s requises", s.secondes),
            )];
        }
        let avant = |lire: &dyn Fn(&Statistiques) -> Option<f64>, unite: &str| {
            base.and_then(|b| lire(&b))
                .zip(lire(&s))
                .map_or_else(String::new, |(a, n)| {
                    format!("départ {a:.0} {unite} ({})", ecart(n, a, unite))
                })
        };
        let mut tuiles = Vec::new();
        if let Some(f) = images {
            let note = self
                .reference_fps
                .filter(|_| base.is_some())
                .map_or_else(String::new, |b| {
                    format!("départ {b:.0} FPS ({})", ecart(f, b, "FPS"))
                });
            tuiles.push(tuile("FPS MOY. (BANC)", format!("{f:.0}"), "FPS", note));
        }
        tuiles.push(tuile(
            "FRÉQUENCE MOY.",
            format!("{:.0}", s.frequence_moyenne),
            "MHz",
            avant(&|x| Some(x.frequence_moyenne), "MHz"),
        ));
        tuiles.push(tuile(
            "CONSO. MOY.",
            s.puissance_moyenne
                .map_or_else(|| "–".to_owned(), |p| format!("{p:.0}")),
            "W",
            avant(&|x| x.puissance_moyenne, "W"),
        ));
        tuiles.push(tuile(
            "TEMPÉRATURE MAX",
            s.temperature_max.to_string(),
            "°C",
            avant(&|x| Some(f64::from(x.temperature_max)), "°C"),
        ));
        tuiles.push(tuile(
            "CHARGE GPU MOY.",
            format!("{:.0}", s.charge_moyenne),
            "%",
            avant(&|x| Some(x.charge_moyenne), "%"),
        ));
        // Ce que le rendu ne voit pas : calcul intensif et mémoire vidéo.
        if let Some(c) = controle.filter(|c| c.executions_calcul > 0) {
            let note = if c.ecarts_calcul == 0 {
                "0 écart à pleine puissance".to_owned()
            } else {
                format!("{} écart(s)", c.ecarts_calcul)
            };
            tuiles.push(tuile(
                "CALCUL VÉRIFIÉ",
                c.executions_calcul.to_string(),
                "exéc.",
                note,
            ));
        }
        if let Some((c, debit)) = controle
            .filter(|c| c.passes > 0)
            .and_then(|c| Some((c, c.bande_passante_lecture_mediane_go_s?)))
        {
            let note = if c.mots_faux == 0 {
                format!("{} passes, 0 erreur", c.passes)
            } else {
                format!("{} mot(s) faux", c.mots_faux)
            };
            tuiles.push(tuile("MÉMOIRE VIDÉO", format!("{debit:.0}"), "Go/s", note));
        }
        tuiles
    }

    fn alertes(&self, mesure: &Mesure) -> Vec<Alerte> {
        let mut alertes = Vec::new();
        let alerte = |titre: &str, detail: String, conseil| Alerte {
            titre: titre.to_owned(),
            detail,
            conseil,
        };
        let rapport = &mesure.rapport;
        if rapport.pilote_lache() {
            alertes.push(alerte(
                "Le pilote a lâché pendant le banc d'essai",
                rapport.erreurs.first().cloned().unwrap_or_default(),
                "Réglage instable : l'assistant passe à un palier plus prudent.",
            ));
        }
        // Les images de contrôle du banc 3D seulement : sans rendu, la dernière passe est un contrôle.
        if let Some(p) = rapport
            .passe()
            .filter(|p| !mesure.sans_rendu && p.erreurs_calcul > 0)
        {
            alertes.push(alerte(
                "Erreurs de calcul",
                format!(
                    "{} image(s) de contrôle sur {} différaient de la référence (jusqu'à {} pixels).",
                    p.erreurs_calcul, p.verifications, p.pixels_differents
                ),
                "La carte calcule faux avec ce réglage, même sans planter : l'assistant passe à un palier plus prudent.",
            ));
        }
        if let Some(s) = rapport.stabilite.as_ref().filter(|_| rapport.controle_en_echec()) {
            alertes.push(alerte(
                titre_du_controle(s),
                s.raisons.join(" "),
                "Le rendu 3D tenait, mais pas le contrôle de stabilité, plus proche d'une IA locale : l'assistant passe \
                 à un palier plus prudent.",
            ));
        }
        if mesure.plantage {
            alertes.push(alerte(
                "Windows a noté un plantage du pilote",
                String::new(),
                "Réglage instable : l'assistant passe à un palier plus prudent.",
            ));
        }
        alertes
    }

    fn ecran_de_mesure(&self, mesure: &Mesure, titre: &str) -> Ecran {
        let depart = self.recherche.is_none() && !self.validation && self.reference.is_none();
        let base = self.reference.filter(|_| !depart && !mesure.sans_rendu);
        let mut ecran = Ecran::nouveau(Vue::Verdict, self.etape(), titre);
        ecran.tuiles = self.tuiles(
            mesure.statistiques,
            base,
            mesure.images(),
            mesure.rapport.stabilite.as_ref(),
        );
        ecran.alertes = self.alertes(mesure);
        ecran
    }

    /// Mesure faussée, coupée ou impossible : rien n'est jugé, on propose de refaire la même.
    fn non_jugee(&mut self, mesure: &Mesure, pourquoi: &str, choix: &[Choix]) -> Issue {
        let en_place = self.en_place();
        self.noter(
            self.moment(),
            &self.etape(),
            en_place,
            Verdict::NonJuge,
            pourquoi.to_owned(),
        );
        let mut ecran = Ecran::nouveau(Vue::Verdict, self.etape(), pourquoi);
        ecran.alertes = self.alertes(mesure);
        self.demander(ecran.boutons(choix))?;
        self.poser(en_place)
    }

    // ------------------------------------------------------------ Carte, personne et fin

    fn poser(&mut self, etat: EtatGpu) -> Issue {
        if self.poste.abandon() {
            return Err(Arret::Abandon);
        }
        if !self.marque {
            self.poste.marquer(self.c.avant).map_err(Arret::Refus)?;
            self.marque = true;
        }
        self.poste.appliquer(etat).map_err(Arret::Refus)?;
        self.a_ecrit = true;
        Ok(())
    }

    fn demander(&mut self, ecran: Ecran) -> Issue<Choix> {
        let ecran = self.habiller(ecran);
        let choix = self.poste.demander(ecran);
        if choix == Choix::ToutAnnuler || self.poste.abandon() {
            Err(Arret::Abandon)
        } else {
            Ok(choix)
        }
    }

    /// Le résultat d'Équilibre et sa mesure de départ débloquent Économie et Performance.
    fn garder_equilibre(&mut self) {
        if self.objectif != Objectif::Equilibre {
            return;
        }
        let Some(reference) = self.reference else {
            return;
        };
        let quand = self.poste.maintenant();
        let mesure_au_banc = self.reference_fps.is_some();
        let equilibre = Equilibre {
            at: quand
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap_or_default(),
            gpu_name: self.c.identite.nom.clone(),
            gpu_uuid: self.c.identite.uuid.clone(),
            driver_version: self.c.identite.pilote.clone(),
            game: Some(self.source()),
            origin: self.depart.brut(),
            result: EtatGpu {
                au_demarrage: false,
                ..self.stable
            }
            .brut(),
            found_offset: self.stable.decalage_coeur > self.depart.decalage_coeur,
            baseline: reference,
            bench_fps: self.reference_fps,
            bench_definition: mesure_au_banc.then_some(self.definition),
            result_stats: self.stable_stats,
            result_fps: self.stable_fps.filter(|_| mesure_au_banc),
            validated: self.valide,
        };
        match self.poste.garder_equilibre(&equilibre) {
            Ok(()) => self.equilibre = Some(equilibre),
            Err(e) => self
                .notes
                .push(format!("Résultat d'Équilibre non enregistré : {e}")),
        }
    }

    fn source(&self) -> String {
        format!(
            "le banc d'essai Aria (Ultra {})",
            definition_en_clair(self.definition)
        )
    }

    fn ecrire_rapport(&mut self, interrompu: bool, issue: &str) {
        let incidents = self.poste.incidents_depuis(self.debut);
        let resultat = if interrompu { self.c.avant } else { self.stable };
        let comparables = self.reference_fps.is_some();
        let passage = Passage {
            objectif: self.objectif,
            carte: self.c.identite.nom.clone(),
            pilote: self.c.identite.pilote.clone(),
            debut: self.debut,
            fin: self.poste.maintenant(),
            source: self.source(),
            avant: self.c.avant,
            depart: self.depart,
            resultat,
            interrompu,
            issue: issue.to_owned(),
            valide: self.valide,
            reference: self.reference,
            reference_fps: self.reference_fps,
            resultat_stats: self.stable_stats,
            resultat_fps: self.stable_fps.filter(|_| comparables),
            resultat_controle: self.stable_controle.clone(),
            precedent: self.precedent.clone(),
            avis: self.avis.clone(),
            etapes: self.etapes.clone(),
            notes: self.notes.clone(),
            incidents,
        };
        self.poste.ecrire_rapport(&passage);
    }

    /// Le choix final, jusqu'à ce que la personne parte.
    fn terminer(&mut self, mut note: Option<String>) -> Issue {
        // Départ impossible, déjà dit à l'écran.
        if note.as_deref() == Some("") {
            return Ok(());
        }
        loop {
            self.poser(self.stable)?;
            let change = !self.stable.meme_reglage(&self.c.avant);
            let (ecran, texte) = self.ecran_de_fin(note.as_deref(), change);
            self.ecrire_rapport(false, &texte);
            let mut ecran = self.habiller(ecran);
            loop {
                match self.poste.demander(ecran.clone()) {
                    Choix::VoirLeRapport => self.poste.ouvrir_le_rapport(),
                    Choix::EnregistrerProfil => {
                        let profil = self.poste.garder_profil(self.stable, &self.note_de_profil());
                        ecran.detail = match profil {
                            Ok(nom) => {
                                ecran.boutons.retain(|b| b.choix != Choix::EnregistrerProfil);
                                format!(
                                    "Enregistré dans « Mes profils » sous le nom « {nom} ». Choisis maintenant si la \
                                     carte garde ce réglage."
                                )
                            }
                            Err(e) => format!("Profil non enregistré : {e}"),
                        };
                    }
                    Choix::Valider => {
                        note = Some(self.valider()?);
                        break;
                    }
                    Choix::RetourEquilibre => {
                        let equilibre = self
                            .equilibre
                            .as_ref()
                            .and_then(Equilibre::reglage)
                            .filter(|e| self.c.limites.permet(e).is_ok());
                        if let Some(e) = equilibre {
                            self.poser(EtatGpu {
                                au_demarrage: false,
                                ..e
                            })?;
                        }
                        return Ok(());
                    }
                    Choix::GarderAuDemarrage => {
                        return self.poser(EtatGpu {
                            au_demarrage: true,
                            ..self.stable
                        });
                    }
                    Choix::ToutAnnuler => return Err(Arret::Abandon),
                    _ => return Ok(()),
                }
            }
        }
    }

    fn note_de_profil(&self) -> String {
        note_de_profil(self.objectif, self.stable_fps, Some(self.definition), self.valide)
    }

    fn ecran_de_fin(&mut self, note: Option<&str>, change: bool) -> (Ecran, String) {
        let mut texte = note.map_or_else(
            || {
                if change {
                    format!(
                        "Meilleur réglage stable : {}. Il est en place jusqu'au prochain redémarrage.",
                        self.stable.decrire()
                    )
                } else {
                    "Aucun palier n'a tenu : la carte est revenue à son réglage de départ.".to_owned()
                }
            },
            str::to_owned,
        );
        if self.objectif == Objectif::Equilibre && self.equilibre.is_some() {
            texte.push_str(" Économie et Performance sont maintenant disponibles.");
        }
        if change && self.c.avant.au_demarrage {
            texte.push_str(
                " Le réglage que tu gardais au démarrage ne l'est plus : choisis « Garder au démarrage » pour garder \
                 celui-ci, ou « Tout annuler » pour le retrouver.",
            );
        }
        let equilibre = self.equilibre.as_ref().and_then(Equilibre::reglage);
        let retour =
            self.objectif != Objectif::Equilibre && equilibre.is_some_and(|e| !e.meme_reglage(&self.stable));
        self.avis = match (self.objectif, self.stable_stats, &self.equilibre) {
            (Objectif::Performance, Some(stats), record) if change => {
                let record = record.as_ref();
                Some(verdict::juger(
                    &stats,
                    self.stable_fps,
                    record.and_then(|r| r.result_stats.as_ref()),
                    record
                        .filter(|r| r.bench_definition == Some(self.definition))
                        .and_then(|r| r.result_fps),
                ))
            }
            _ => None,
        };
        let deconseille = self
            .avis
            .as_ref()
            .is_some_and(|a| a.genre == verdict::Genre::NeVautPasLeCoup);
        let mut choix = Vec::new();
        if retour && deconseille {
            choix.push(Choix::RetourEquilibre);
        }
        if change && !self.valide {
            choix.push(Choix::Valider);
        }
        if change {
            // Un refus de la tâche annulerait tout : elle n'est proposée que si elle peut être créée.
            if self.c.demarrage_possible {
                choix.push(Choix::GarderAuDemarrage);
            }
            choix.push(Choix::GarderJusquAuRedemarrage);
        }
        if retour && !deconseille {
            choix.push(Choix::RetourEquilibre);
        }
        if change {
            choix.extend([Choix::EnregistrerProfil, Choix::VoirLeRapport, Choix::ToutAnnuler]);
        } else {
            choix.push(Choix::VoirLeRapport);
            choix.push(Choix::Fermer);
        }
        let mut ecran = Ecran::nouveau(Vue::Termine, "TERMINÉ", texte.clone()).boutons(&choix);
        ecran.avis.clone_from(&self.avis);
        if change {
            "« Enregistrer dans Mes profils » le note sous un nom, pour le retrouver plus tard, quel que soit ton choix."
                .clone_into(&mut ecran.detail);
        }
        if let Some(stats) = self.stable_stats.filter(|_| change) {
            ecran.tuiles = self.tuiles(
                stats,
                self.reference,
                self.stable_fps,
                self.stable_controle.as_ref(),
            );
        }
        (ecran, texte)
    }

    /// Remet le réglage d'avant ; sa tâche de démarrage comprise, si elle peut encore être créée.
    fn remettre_avant(&mut self) -> Result<(), String> {
        self.poste.appliquer(self.c.avant).or_else(|refus| {
            if self.c.avant.au_demarrage {
                self.poste.appliquer(EtatGpu {
                    au_demarrage: false,
                    ..self.c.avant
                })
            } else {
                Err(refus)
            }
        })
    }

    /// Vrai si la carte a retrouvé son réglage d'avant, ou ne l'a jamais quitté.
    fn abandonner(&mut self) -> bool {
        let etape = self.etape();
        let remis = self.remettre_avant();
        let rendue = remis.is_ok() || !self.a_ecrit;
        let texte = match remis {
            Ok(()) => format!(
                "Assistant abandonné ({etape}) : la carte est revenue à son réglage d'avant ({}).",
                self.c.avant.decrire()
            ),
            Err(e) => format!(
                "Assistant abandonné ({etape}), mais le pilote a refusé le réglage d'avant : {e}. Redémarre le PC pour \
                 revenir aux valeurs d'usine."
            ),
        };
        self.ecrire_rapport(true, &texte);
        rendue
    }

    fn interrompre(&mut self, pourquoi: &str) -> bool {
        // Le moteur est revenu au palier d'avant le refus ; on revient plus loin, au réglage d'avant l'assistant.
        let rendue = self.remettre_avant().is_ok() || !self.a_ecrit;
        let texte = format!("Le pilote a refusé un réglage : {pourquoi}");
        self.ecrire_rapport(true, &texte);
        let ecran = self.habiller(
            Ecran::nouveau(Vue::Termine, "ASSISTANT INTERROMPU", texte)
                .boutons(&[Choix::Fermer, Choix::VoirLeRapport]),
        );
        while self.poste.demander(ecran.clone()) == Choix::VoirLeRapport {
            self.poste.ouvrir_le_rapport();
        }
        rendue
    }
}

/// « , images et calculs vérifiés » : ce que le palier a passé.
fn verifie(mesure: &Mesure) -> String {
    match &mesure.rapport.stabilite {
        Some(s) if s.passes > 0 => {
            let images = if mesure.sans_rendu { "" } else { "images, " };
            let debit = debit_de(mesure).map_or_else(String::new, |d| format!(", {d:.0} Go/s"));
            format!(", {images}calculs et mémoire vérifiés{debit}")
        }
        Some(s) if s.executions_calcul > 0 => ", images et calculs vérifiés".to_owned(),
        _ => ", images vérifiées".to_owned(),
    }
}

fn debit_de(mesure: &Mesure) -> Option<f64> {
    mesure
        .rapport
        .stabilite
        .as_ref()
        .filter(|s| s.passes > 0)
        .and_then(|s| s.bande_passante_lecture_mediane_go_s)
}

fn raison_d_instabilite(mesure: &Mesure) -> String {
    match &mesure.rapport.stabilite {
        Some(s) if mesure.rapport.controle_en_echec() => titre_du_controle(s).to_lowercase(),
        _ if mesure.rapport.erreurs_de_calcul() => "erreurs de calcul".to_owned(),
        _ => "plantage".to_owned(),
    }
}

/// « +3 », « -4 », « 0 ».
fn signe(valeur: f64) -> String {
    let rond = valeur.round();
    if rond > 0.0 {
        format!("+{rond:.0}")
    } else if rond < 0.0 {
        format!("{rond:.0}")
    } else {
        "0".to_owned()
    }
}

/// Un contrôle arrêté ou impossible laisse le palier sans jugement.
fn coupe(passes: &[Execution]) -> Option<String> {
    let rapport = &passes
        .iter()
        .find(|e| !e.rapport.termine() && !e.rapport.instable())?
        .rapport;
    Some(if rapport.interrompu() {
        "Contrôle de stabilité arrêté avant la fin : palier non jugé".to_owned()
    } else {
        format!(
            "Contrôle de stabilité impossible ({}) : palier non jugé",
            rapport.erreurs.first().unwrap_or(&rapport.statut)
        )
    })
}

fn reunir(rendu: Rapport, controles: &[Execution]) -> Rapport {
    Rapport::reunir(rendu, controles.iter().map(|e| e.rapport.clone()).collect())
}

#[cfg(test)]
mod tests;
