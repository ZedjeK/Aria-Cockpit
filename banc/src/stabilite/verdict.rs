//! Le verdict des contrôles de stabilité : ce qu'ils ont mesuré, jugé. Des fonctions pures, sans carte.
//!
//! Échec au moindre signe d'instabilité (donnée relue fausse, calcul faux, pilote qui lâche) ; attention si la bande
//! passante n'augmente pas ou recule en chauffant, ou si le test n'a pas pu tout vérifier.

use serde::Serialize;

use crate::options::Controle;

/// Mots écrasés exprès par l'auto-contrôle de la mémoire.
pub const MOTS_FAUSSES: u64 = 64;
/// Résultats d'une exécution du calcul vérifié (4096 groupes de 256 fils).
pub const FILS: u64 = 4096 * 256;
/// Gain de bande passante sous lequel un palier mémoire n'est pas « plus rapide » que le précédent.
const GAIN_MINIMAL: f64 = 0.005;
/// Changements d'état sous lesquels le test des transitions n'a pas vraiment fait bouger la carte.
const CHANGEMENTS_MINIMAUX: u32 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Statut {
    Reussi,
    Attention,
    #[default]
    Echec,
}

/// Une passe sur toute la mémoire testée : écriture, puis relecture vérifiée.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PasseMemoire {
    /// Ordre d'accès mélangé (comme l'inférence d'un LLM) plutôt que linéaire.
    pub melange: bool,
    pub ecriture_go_s: f64,
    pub lecture_go_s: f64,
}

/// Une adresse ou un fil fautif.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MotFaux {
    pub numero: u64,
    pub attendu: String,
    pub relu: String,
}

impl MotFaux {
    #[must_use]
    pub fn nouveau(numero: u64, attendu: u32, relu: u32) -> Self {
        Self {
            numero,
            attendu: format!("0x{attendu:08X}"),
            relu: format!("0x{relu:08X}"),
        }
    }
}

/// Ce qu'une phase des transitions a donné, tous cycles confondus.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phase {
    pub phase: String,
    pub executions: u64,
    pub ecarts: u64,
    pub mots_faux: u64,
}

/// Le résultat d'un contrôle de stabilité.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stabilite {
    pub mode: Controle,
    pub auto_controle: bool,
    pub statut: Statut,
    pub raisons: Vec<String>,
    pub avertissements: Vec<String>,
    pub duree_s: f64,
    pub phase_calcul_seul_s: f64,
    pub memoire_testee_gio: f64,
    pub passes: usize,
    pub mots_faux: u64,
    pub bits_faux: u64,
    pub bande_passante_lecture_mediane_go_s: Option<f64>,
    pub bande_passante_ecriture_mediane_go_s: Option<f64>,
    pub bande_passante_debut_go_s: Option<f64>,
    pub bande_passante_fin_go_s: Option<f64>,
    pub bande_passante_precedente_go_s: Option<f64>,
    /// Plus de fréquence mémoire, pas plus de bande passante : la GDDR6X corrige au lieu d'accélérer.
    pub pas_plus_rapide: bool,
    pub executions_calcul: u64,
    pub ecarts_calcul: u64,
    pub iterations_calcul: u32,
    pub fils_fautifs_distincts: usize,
    pub premieres_erreurs: Vec<MotFaux>,
    pub premiers_ecarts_calcul: Vec<MotFaux>,
    pub executions_tenseurs: u64,
    pub ecarts_tenseurs: u64,
    pub warps_tenseurs_fautifs: usize,
    pub debit_tenseurs_tops: Option<f64>,
    pub premiers_ecarts_tenseurs: Vec<MotFaux>,
    pub tenseurs_non_testes: Option<String>,
    pub cycles_transitions: u64,
    pub mots_faux_transitions: u64,
    pub ecarts_calcul_transitions: u64,
    /// Changements d'état ou de fréquence mémoire relevés ; absent si l'état n'a pas pu être lu.
    pub changements_etat: Option<u32>,
    pub etats_observes: Vec<String>,
    #[serde(rename = "plageCoeurMHz")]
    pub plage_coeur_mhz: Option<String>,
    #[serde(rename = "plageMemoireMHz")]
    pub plage_memoire_mhz: Option<String>,
    pub phases_transitions: Vec<Phase>,
}

/// Ce que le test de la mémoire a mesuré.
#[derive(Debug, Clone, Default)]
pub struct MesureMemoire {
    pub passes: Vec<PasseMemoire>,
    pub mots_faux: u64,
    pub bits_faux: u64,
    /// Bande passante en lecture du palier précédent, pour vérifier que la mémoire va plus vite.
    pub precedente_go_s: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MesureCalcul {
    pub executions: u64,
    pub ecarts: u64,
}

#[derive(Debug, Clone)]
pub enum MesureTenseurs {
    Testes {
        executions: u64,
        faux: u64,
        /// L'auto-contrôle a-t-il vu la faute faite exprès ?
        faute_vue: Option<bool>,
    },
    /// Impossible sur ce PC : jamais « instable ».
    NonTestes(String),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MesureTransitions {
    pub cycles: u64,
    pub mots_faux: u64,
    pub ecarts: u64,
    pub changements_etat: Option<u32>,
}

/// Tout ce qu'un contrôle a mesuré ; seules les parties jouées sont remplies.
#[derive(Debug, Clone, Default)]
pub struct Mesures {
    pub memoire: Option<MesureMemoire>,
    pub calcul: Option<MesureCalcul>,
    pub tenseurs: Option<MesureTenseurs>,
    pub transitions: Option<MesureTransitions>,
}

fn arrondi(valeur: f64) -> f64 {
    (valeur * 10.0).round() / 10.0
}

fn mediane(valeurs: impl Iterator<Item = f64>) -> Option<f64> {
    let mut triees: Vec<f64> = valeurs.filter(|v| v.is_finite()).collect();
    triees.sort_by(f64::total_cmp);
    triees.get(triees.len() / 2).copied().map(arrondi)
}

impl Stabilite {
    /// Juge ce qui a été mesuré. `echecs` : ce qui a arrêté le test (pilote qui lâche, mémoire refusée…).
    #[must_use]
    pub fn conclure(
        mode: Controle,
        auto_controle: bool,
        mesures: &Mesures,
        echecs: &[String],
        demandee_s: f64,
        reelle_s: f64,
    ) -> Self {
        let mut r = Self {
            mode,
            auto_controle,
            duree_s: arrondi(reelle_s),
            ..Self::default()
        };
        let arrets: Vec<String> = echecs
            .iter()
            .map(|e| {
                format!("Le test s'est arrêté : {e} Le pilote a lâché sous la charge : réglage instable.")
            })
            .collect();
        let mut raisons = Vec::new();
        let mut avertissements = Vec::new();
        let mut manques = Vec::new();

        if let Some(memoire) = &mesures.memoire {
            r.juger_la_memoire(memoire, &mut raisons, &mut avertissements);
            if memoire.mots_faux != MOTS_FAUSSES {
                manques.push(format!(
                    "Mémoire : {} mot(s) faux trouvés au lieu des {MOTS_FAUSSES} faussés exprès.",
                    memoire.mots_faux
                ));
            }
        }
        if let Some(calcul) = mesures.calcul {
            r.executions_calcul = calcul.executions;
            r.ecarts_calcul = calcul.ecarts;
            if calcul.ecarts > 0 {
                raisons.push(format!(
                    "Calcul : {} résultat(s) différent(s) sur {} exécutions d'un calcul identique. Le cœur graphique fait des erreurs avec ce réglage (décalage de fréquence ou undervolt).",
                    calcul.ecarts, calcul.executions
                ));
            }
            if calcul.ecarts < FILS * 99 / 100 {
                manques.push(format!(
                    "Calcul : {} écart(s) trouvés pour {FILS} résultats faussés exprès.",
                    calcul.ecarts
                ));
            }
        }
        match &mesures.tenseurs {
            Some(MesureTenseurs::Testes {
                executions,
                faux,
                faute_vue,
            }) => {
                r.executions_tenseurs = *executions;
                r.ecarts_tenseurs = *faux;
                if *faux > 0 {
                    raisons.push(format!(
                        "Cœurs Tensor : {faux} résultat(s) faux sur {executions} exécutions d'un calcul INT8 identique. Une IA locale (LLM, génération d'images) peut donner des résultats faux ou planter avec ce réglage."
                    ));
                }
                if *faute_vue != Some(true) {
                    manques.push(
                        "Cœurs Tensor : la faute faite exprès n'a pas été vue sur tous les warps.".to_owned(),
                    );
                }
            }
            Some(MesureTenseurs::NonTestes(pourquoi)) => {
                r.tenseurs_non_testes = Some(pourquoi.clone());
                avertissements.push(format!("Cœurs Tensor non testés : {pourquoi}"));
                manques.push(format!("Cœurs Tensor : auto-contrôle impossible ({pourquoi})."));
            }
            None => {}
        }
        if let Some(transitions) = mesures.transitions {
            r.juger_les_transitions(transitions, &mut raisons, &mut avertissements);
            if transitions.mots_faux < MOTS_FAUSSES {
                manques.push(format!(
                    "Transitions : {} mot(s) faux trouvés pour {MOTS_FAUSSES} faussés exprès.",
                    transitions.mots_faux
                ));
            }
            if transitions.ecarts < FILS * 99 / 100 {
                manques.push(format!(
                    "Transitions : {} écart(s) trouvés pour {FILS} résultats faussés exprès.",
                    transitions.ecarts
                ));
            }
        }

        let non_testes = matches!(mesures.tenseurs, Some(MesureTenseurs::NonTestes(_)));
        if reelle_s < demandee_s.min(600.0) * 0.9 && echecs.is_empty() && !non_testes {
            avertissements.push(format!(
                "Test arrêté avant la fin ({reelle_s:.0} s sur {demandee_s:.0} s) : verdict moins sûr."
            ));
        }

        if auto_controle {
            // Les erreurs ont été mises exprès : le test réussit s'il les retrouve toutes, sans rien qui l'arrête.
            r.raisons = arrets.into_iter().chain(manques).collect();
            r.statut = if r.raisons.is_empty() {
                Statut::Reussi
            } else {
                Statut::Echec
            };
        } else {
            r.raisons = arrets.into_iter().chain(raisons).collect();
            r.statut = if !r.raisons.is_empty() {
                Statut::Echec
            } else if !avertissements.is_empty() {
                Statut::Attention
            } else {
                Statut::Reussi
            };
            r.avertissements = avertissements;
        }
        r
    }

    fn juger_la_memoire(
        &mut self,
        memoire: &MesureMemoire,
        raisons: &mut Vec<String>,
        avertissements: &mut Vec<String>,
    ) {
        self.passes = memoire.passes.len();
        self.mots_faux = memoire.mots_faux;
        self.bits_faux = memoire.bits_faux;
        if memoire.mots_faux > 0 {
            raisons.push(format!(
                "Mémoire : {} mot(s) relu(s) faux ({} bit(s) inversé(s)) sur {} passes. La mémoire vidéo n'est pas stable avec ce réglage.",
                memoire.mots_faux,
                memoire.bits_faux,
                memoire.passes.len()
            ));
        }
        let lineaires: Vec<&PasseMemoire> = memoire.passes.iter().filter(|p| !p.melange).collect();
        self.bande_passante_lecture_mediane_go_s = mediane(lineaires.iter().map(|p| p.lecture_go_s));
        self.bande_passante_ecriture_mediane_go_s = mediane(lineaires.iter().map(|p| p.ecriture_go_s));
        // En chauffant : la fin comparée au début (la GDDR6X renvoie ses erreurs, ce qui coûte de la bande passante).
        if lineaires.len() >= 8 {
            let quart = lineaires.len() / 4;
            let debut = mediane(lineaires.iter().take(quart).map(|p| p.lecture_go_s));
            let fin = mediane(lineaires.iter().rev().take(quart).map(|p| p.lecture_go_s));
            self.bande_passante_debut_go_s = debut;
            self.bande_passante_fin_go_s = fin;
            if let (Some(debut), Some(fin)) = (debut, fin)
                && fin < debut * 0.97
            {
                avertissements.push(format!(
                    "Bande passante en baisse pendant le contrôle : {debut:.0} Go/s au début, {fin:.0} Go/s à la fin (−{:.0} %). Un autre programme qui se sert de la carte peut suffire ; sinon, signe possible d'erreurs corrigées par renvoi (GDDR6X).",
                    (1.0 - fin / debut) * 100.0
                ));
            }
        }
        if let (Some(avant), Some(maintenant)) =
            (memoire.precedente_go_s, self.bande_passante_lecture_mediane_go_s)
        {
            self.bande_passante_precedente_go_s = Some(avant);
            if maintenant <= avant * (1.0 + GAIN_MINIMAL) {
                self.pas_plus_rapide = true;
                avertissements.push(format!(
                    "Ce réglage n'est pas plus rapide que le précédent ({maintenant:.0} Go/s contre {avant:.0} Go/s) : au-delà d'un certain point, la GDDR6X corrige des erreurs au lieu d'aller plus vite. Garde le palier précédent."
                ));
            }
        }
    }

    fn juger_les_transitions(
        &mut self,
        mesure: MesureTransitions,
        raisons: &mut Vec<String>,
        avertissements: &mut Vec<String>,
    ) {
        self.cycles_transitions = mesure.cycles;
        self.mots_faux_transitions = mesure.mots_faux;
        self.ecarts_calcul_transitions = mesure.ecarts;
        self.changements_etat = mesure.changements_etat;
        if mesure.mots_faux > 0 {
            raisons.push(format!(
                "Transitions : {} mot(s) de mémoire relu(s) faux après un changement d'état de la carte (repos, charge). La mémoire ne tient pas quand sa fréquence change avec ce réglage.",
                mesure.mots_faux
            ));
        }
        if mesure.ecarts > 0 {
            raisons.push(format!(
                "Transitions : {} résultat(s) de calcul différent(s) quand la carte change d'état. Le cœur fait des erreurs à fréquence et tension variables avec ce réglage (le décalage GPU s'applique aussi aux basses tensions du bureau).",
                mesure.ecarts
            ));
        }
        if mesure.cycles == 0 {
            avertissements.push(
                "Transitions : aucun cycle complet (repos, rafales de 5, 20, 50 et 100 %) n'a pu être mené : verdict moins sûr. Allonge la durée du test.".to_owned(),
            );
        }
        match mesure.changements_etat {
            None => avertissements.push(
                "Transitions : l'état de la carte n'a pas pu être relevé (nvml.dll indisponible) : rien ne prouve que le test l'a fait changer d'état.".to_owned(),
            ),
            Some(n) if n < CHANGEMENTS_MINIMAUX => avertissements.push(format!(
                "Transitions : la carte n'a presque pas changé d'état pendant le test ({n} changement(s)) : verdict moins sûr. Un autre programme qui la charge, le mode « performances maximales » ou un pilote qui ne baisse pas ses fréquences l'explique."
            )),
            Some(_) => {}
        }
    }

    /// Le contrôle en une phrase, pour les remarques du rapport.
    #[must_use]
    pub fn resume(&self) -> String {
        let mut parties = Vec::new();
        if self.mode == Controle::Transitions {
            parties.push(format!(
                "transitions : {} cycle(s), {} mot(s) de mémoire faux, {} écart(s) de calcul",
                self.cycles_transitions, self.mots_faux_transitions, self.ecarts_calcul_transitions
            ));
        }
        if self.executions_tenseurs > 0 {
            let debit = self
                .debit_tenseurs_tops
                .map(|t| format!(", {t:.0} TOPS"))
                .unwrap_or_default();
            parties.push(format!(
                "cœurs Tensor : {} exécutions INT8 vérifiées, {} résultat(s) faux{debit}",
                self.executions_tenseurs, self.ecarts_tenseurs
            ));
        }
        if let Some(pourquoi) = &self.tenseurs_non_testes {
            parties.push(format!("cœurs Tensor non testés ({pourquoi})"));
        }
        if self.executions_calcul > 0 {
            parties.push(format!(
                "calcul : {} exécutions vérifiées, {} écart(s)",
                self.executions_calcul, self.ecarts_calcul
            ));
        }
        if self.passes > 0 {
            let gio = format!("{:.1}", self.memoire_testee_gio).replace('.', ",");
            let lecture = self
                .bande_passante_lecture_mediane_go_s
                .map(|l| format!(", lecture médiane {l:.0} Go/s"))
                .unwrap_or_default();
            parties.push(format!(
                "mémoire : {gio} Gio, {} passes, {} mot(s) faux{lecture}",
                self.passes, self.mots_faux
            ));
        }
        let verdict = match self.statut {
            Statut::Reussi if self.auto_controle => {
                "auto-contrôle réussi : le test voit bien les erreurs".to_owned()
            }
            Statut::Reussi => "aucun signe d'instabilité".to_owned(),
            Statut::Attention => format!("à surveiller : {}", self.avertissements.join(" ")),
            Statut::Echec if self.auto_controle => format!("auto-contrôle raté : {}", self.raisons.join(" ")),
            Statut::Echec => format!("réglage instable : {}", self.raisons.join(" ")),
        };
        format!("Contrôle de stabilité ({}) : {verdict}", parties.join(" ; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque passe linéaire est suivie d'une passe mélangée, comme dans le vrai test.
    fn passes(lectures: &[f64]) -> Vec<PasseMemoire> {
        lectures
            .iter()
            .flat_map(|&l| {
                [(false, l), (true, l / 2.0)].map(|(melange, debit)| PasseMemoire {
                    melange,
                    ecriture_go_s: debit,
                    lecture_go_s: debit,
                })
            })
            .collect()
    }

    fn memoire(lectures: &[f64], mots_faux: u64, precedente: Option<f64>) -> Stabilite {
        let mesures = Mesures {
            memoire: Some(MesureMemoire {
                passes: passes(lectures),
                mots_faux,
                bits_faux: mots_faux,
                precedente_go_s: precedente,
            }),
            calcul: Some(MesureCalcul {
                executions: 800,
                ecarts: 0,
            }),
            ..Mesures::default()
        };
        Stabilite::conclure(Controle::Memoire, false, &mesures, &[], 90.0, 90.0)
    }

    fn calcul(ecarts: u64, echecs: &[String]) -> Stabilite {
        let mesures = Mesures {
            calcul: Some(MesureCalcul {
                executions: 2384,
                ecarts,
            }),
            ..Mesures::default()
        };
        Stabilite::conclure(Controle::Calcul, false, &mesures, echecs, 60.0, 60.0)
    }

    fn auto_memoire(mots_faux: u64, ecarts: u64) -> Stabilite {
        let mesures = Mesures {
            memoire: Some(MesureMemoire {
                passes: passes(&[700.0, 700.0]),
                mots_faux,
                bits_faux: mots_faux,
                precedente_go_s: None,
            }),
            calcul: Some(MesureCalcul {
                executions: 300,
                ecarts,
            }),
            ..Mesures::default()
        };
        Stabilite::conclure(Controle::Memoire, true, &mesures, &[], 20.0, 20.0)
    }

    fn transitions(mesure: MesureTransitions, auto: bool, echecs: &[String]) -> Stabilite {
        let mesures = Mesures {
            transitions: Some(mesure),
            ..Mesures::default()
        };
        Stabilite::conclure(Controle::Transitions, auto, &mesures, echecs, 40.0, 40.0)
    }

    const SAINES: MesureTransitions = MesureTransitions {
        cycles: 2,
        mots_faux: 0,
        ecarts: 0,
        changements_etat: Some(21),
    };

    #[test]
    fn un_calcul_sans_ecart_reussit() {
        let r = calcul(0, &[]);
        assert_eq!(r.statut, Statut::Reussi);
        assert_eq!(r.executions_calcul, 2384);
        assert!(r.raisons.is_empty());
    }

    #[test]
    fn des_ecarts_de_calcul_font_echouer_meme_sans_plantage() {
        let r = calcul(17_130, &[]);
        assert_eq!(r.statut, Statut::Echec);
        assert!(r.raisons[0].starts_with("Calcul : 17130"));
    }

    #[test]
    fn un_pilote_qui_lache_fait_echouer() {
        let r = calcul(0, &["la carte ne répond plus.".to_owned()]);
        assert_eq!(r.statut, Statut::Echec);
        assert!(r.raisons[0].contains("pilote a lâché"));
    }

    #[test]
    fn un_seul_mot_relu_faux_fait_echouer() {
        let r = memoire(&[702.0, 702.0, 701.0], 1, None);
        assert_eq!(r.statut, Statut::Echec);
        assert_eq!(r.mots_faux, 1);
    }

    #[test]
    fn la_bande_passante_est_la_mediane_des_passes_lineaires() {
        let r = memoire(&[700.0, 702.0, 701.0], 0, None);
        assert_eq!(r.statut, Statut::Reussi);
        assert_eq!(r.passes, 6);
        assert_eq!(r.bande_passante_lecture_mediane_go_s, Some(701.0));
    }

    #[test]
    fn un_palier_memoire_doit_etre_plus_rapide_que_le_precedent() {
        // Même débit, puis +0,3 % (sous le seuil de 0,5 %), puis +1,7 %.
        for (maintenant, precedent, pas_plus_rapide) in
            [(702.0, 702.0, true), (702.0, 700.0, true), (702.0, 690.0, false)]
        {
            let r = memoire(&[maintenant; 3], 0, Some(precedent));
            assert_eq!(
                r.pas_plus_rapide, pas_plus_rapide,
                "{maintenant} contre {precedent}"
            );
            let attendu = if pas_plus_rapide {
                Statut::Attention
            } else {
                Statut::Reussi
            };
            assert_eq!(r.statut, attendu);
        }
    }

    #[test]
    fn une_bande_passante_qui_baisse_en_chauffant_est_signalee() {
        let r = memoire(&[700.0, 700.0, 690.0, 680.0, 670.0, 665.0, 660.0, 660.0], 0, None);
        assert_eq!(r.statut, Statut::Attention);
        assert_eq!(r.bande_passante_debut_go_s, Some(700.0));
        assert_eq!(r.bande_passante_fin_go_s, Some(660.0));
    }

    #[test]
    fn l_auto_controle_exige_toutes_les_erreurs_injectees() {
        assert_eq!(auto_memoire(MOTS_FAUSSES, FILS).statut, Statut::Reussi);
        assert_eq!(auto_memoire(0, FILS).statut, Statut::Echec);
        assert_eq!(auto_memoire(MOTS_FAUSSES, 0).statut, Statut::Echec);
    }

    #[test]
    fn des_transitions_saines_reussissent() {
        let r = transitions(SAINES, false, &[]);
        assert_eq!(r.statut, Statut::Reussi);
        assert_eq!(r.cycles_transitions, 2);
        assert_eq!(r.changements_etat, Some(21));
    }

    #[test]
    fn une_memoire_ou_un_calcul_faux_apres_un_changement_d_etat_fait_echouer() {
        let memoire = MesureTransitions {
            mots_faux: 5,
            ..SAINES
        };
        let r = transitions(memoire, false, &[]);
        assert_eq!(r.statut, Statut::Echec);
        assert!(r.raisons[0].starts_with("Transitions : 5 mot(s)"));

        let calcul = MesureTransitions { ecarts: 3, ..SAINES };
        let r = transitions(calcul, false, &[]);
        assert_eq!(r.statut, Statut::Echec);
        assert!(r.raisons[0].starts_with("Transitions : 3 résultat(s)"));
    }

    #[test]
    fn des_transitions_qui_ne_prouvent_rien_ne_sont_qu_un_avertissement() {
        for (mesure, dit) in [
            (
                MesureTransitions {
                    changements_etat: Some(1),
                    ..SAINES
                },
                "presque pas changé d'état",
            ),
            (
                MesureTransitions {
                    changements_etat: None,
                    ..SAINES
                },
                "nvml.dll indisponible",
            ),
            (MesureTransitions { cycles: 0, ..SAINES }, "aucun cycle complet"),
        ] {
            let r = transitions(mesure, false, &[]);
            assert_eq!(r.statut, Statut::Attention, "{dit}");
            assert!(r.avertissements[0].contains(dit), "{dit}");
            assert!(r.raisons.is_empty());
        }
    }

    #[test]
    fn l_auto_controle_des_transitions_voit_les_deux_sortes_d_erreurs() {
        let tout = MesureTransitions {
            mots_faux: 320,
            ecarts: FILS,
            ..SAINES
        };
        let r = transitions(tout, true, &[]);
        assert_eq!(r.statut, Statut::Reussi);
        assert!(r.avertissements.is_empty());

        let r = transitions(
            MesureTransitions {
                mots_faux: 10,
                ..tout
            },
            true,
            &[],
        );
        assert!(r.raisons[0].starts_with("Transitions : 10 mot(s) faux trouvés pour 64"));

        let r = transitions(MesureTransitions { ecarts: 100, ..tout }, true, &[]);
        assert!(r.raisons[0].starts_with("Transitions : 100 écart(s) trouvés"));

        let r = transitions(tout, true, &["la carte ne répond plus.".to_owned()]);
        assert_eq!(r.statut, Statut::Echec);
    }

    #[test]
    fn des_coeurs_tensor_non_testes_ne_sont_jamais_un_echec() {
        let mesures = Mesures {
            tenseurs: Some(MesureTenseurs::NonTestes("pas de carte NVIDIA.".to_owned())),
            ..Mesures::default()
        };
        let r = Stabilite::conclure(Controle::Tenseurs, false, &mesures, &[], 60.0, 0.1);
        assert_eq!(r.statut, Statut::Attention);
        assert_eq!(r.avertissements.len(), 1);
        let auto = Stabilite::conclure(Controle::Tenseurs, true, &mesures, &[], 20.0, 0.1);
        assert_eq!(auto.statut, Statut::Echec);
    }

    #[test]
    fn l_auto_controle_tensor_exige_que_la_faute_soit_vue() {
        for (faute_vue, statut) in [(Some(true), Statut::Reussi), (Some(false), Statut::Echec)] {
            let mesures = Mesures {
                tenseurs: Some(MesureTenseurs::Testes {
                    executions: 80,
                    faux: 0,
                    faute_vue,
                }),
                ..Mesures::default()
            };
            let r = Stabilite::conclure(Controle::Tenseurs, true, &mesures, &[], 20.0, 20.0);
            assert_eq!(r.statut, statut);
        }
    }

    #[test]
    fn un_test_arrete_avant_la_fin_est_signale() {
        let mesures = Mesures {
            calcul: Some(MesureCalcul {
                executions: 40,
                ecarts: 0,
            }),
            ..Mesures::default()
        };
        let r = Stabilite::conclure(Controle::Calcul, false, &mesures, &[], 60.0, 10.0);
        assert_eq!(r.statut, Statut::Attention);
        assert!(r.avertissements[0].contains("avant la fin"));
    }

    #[test]
    fn le_rapport_garde_les_noms_de_la_0_30() {
        let json = serde_json::to_string(&memoire(&[702.0], 0, Some(690.0))).unwrap_or_default();
        for nom in [
            "\"mode\":\"memoire\"",
            "\"statut\":\"reussi\"",
            "\"bandePassanteLectureMedianeGoS\":702.0",
            "\"pasPlusRapide\":false",
            "\"plageCoeurMHz\":null",
        ] {
            assert!(json.contains(nom), "{nom}");
        }
    }
}
