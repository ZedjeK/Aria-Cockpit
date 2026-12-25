//! Le test du banc d'essai : chaque contrôle de l'assistant, en court, au réglage que la carte a déjà. Il dit si un
//! problème vient du banc, de la carte ou d'ailleurs. Rien n'est réglé : il n'a pas besoin des droits.

use aria_pc::incidents::Incident;
use serde::Serialize;
use time::OffsetDateTime;

use super::banc::{Controle, Rapport, Stabilite};
use super::deroule::{Execution, Passe};
use super::mesurer::plantage;

/// Le temps de retrouver les erreurs injectées exprès ; le banc ne va pas au-delà.
const AUTO_CONTROLE_S: u32 = 20;
const CALCUL_S: u32 = 15;
/// Un tiers de calcul, puis la mémoire seule.
const MEMOIRE_S: u32 = 24;
const TENSEURS_S: u32 = 10;
/// Deux cycles entre repos et charge.
const TRANSITIONS_S: u32 = 35;
const RENDU_S: u32 = 15;

/// Une étape du test, dans l'ordre où elle se joue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    AutoControle,
    Calcul,
    Memoire,
    Tenseurs,
    Transitions,
    Rendu,
}

impl Etape {
    /// Le rendu en dernier : lui seul prend tout l'écran.
    pub const TOUTES: [Self; 6] = [
        Self::AutoControle,
        Self::Calcul,
        Self::Memoire,
        Self::Tenseurs,
        Self::Transitions,
        Self::Rendu,
    ];

    #[must_use]
    pub fn nom(self) -> &'static str {
        match self {
            Self::AutoControle => "Auto-contrôle",
            Self::Calcul => "Calcul vérifié",
            Self::Memoire => "Mémoire vidéo",
            Self::Tenseurs => "Cœurs Tensor",
            Self::Transitions => "Transitions",
            Self::Rendu => "Rendu 3D",
        }
    }

    /// La passe du banc ; `definition` : celle du rendu.
    #[must_use]
    pub fn passe(self, definition: u32) -> Passe {
        let controle = |controle, secondes| Passe::Controle {
            controle,
            secondes,
            precedent: None,
        };
        match self {
            Self::AutoControle => controle(Controle::AutoControle, AUTO_CONTROLE_S),
            Self::Calcul => controle(Controle::Calcul, CALCUL_S),
            Self::Memoire => controle(Controle::Memoire, MEMOIRE_S),
            Self::Tenseurs => controle(Controle::Tenseurs, TENSEURS_S),
            Self::Transitions => controle(Controle::Transitions, TRANSITIONS_S),
            Self::Rendu => Passe::Rendu {
                definition,
                secondes: RENDU_S,
            },
        }
    }
}

/// La durée relevée de tout le test, en secondes.
#[must_use]
pub fn duree_totale() -> u32 {
    Etape::TOUTES.iter().map(|e| e.passe(1080).secondes()).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Reussi,
    ASurveiller,
    NonTeste,
    /// La carte calcule ou relit faux : le banc, lui, a fait son travail.
    CarteInstable,
    /// Le pilote s'est arrêté en route.
    PiloteArrete,
    /// Le banc n'a pas rendu de résultat, ou ne voit pas les erreurs faites exprès.
    BancEnPanne,
}

impl Verdict {
    #[must_use]
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Reussi => "Réussi",
            Self::ASurveiller => "À surveiller",
            Self::NonTeste => "Non testé",
            Self::CarteInstable => "Erreurs de la carte",
            Self::PiloteArrete => "Pilote arrêté",
            Self::BancEnPanne => "En panne",
        }
    }
}

/// Ce qu'une étape a donné.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ligne {
    pub nom: &'static str,
    pub verdict: Verdict,
    pub libelle: &'static str,
    /// Une phrase : le chiffre utile, ou la raison.
    pub detail: String,
    /// Pour le rapport seulement : ce que la carte a fait, et les remarques du banc.
    #[serde(skip)]
    pub complements: Vec<String>,
}

impl Ligne {
    fn nouvelle(etape: Etape, verdict: Verdict, detail: impl Into<String>) -> Self {
        Self {
            nom: etape.nom(),
            verdict,
            libelle: verdict.libelle(),
            detail: detail.into(),
            complements: Vec::new(),
        }
    }

    /// L'étape n'a pas été jouée, ou pas jusqu'au bout.
    #[must_use]
    pub fn non_testee(etape: Etape, pourquoi: &str) -> Self {
        Self::nouvelle(etape, Verdict::NonTeste, pourquoi)
    }

    /// Inutile de continuer : le pilote vient de lâcher.
    #[must_use]
    pub fn arrete_le_test(&self) -> bool {
        self.verdict == Verdict::PiloteArrete
    }
}

/// Le pilote a retiré la carte au banc : le code de Direct3D le dit.
fn pilote_parti(rapport: &Rapport) -> bool {
    rapport.erreurs.iter().any(|e| {
        ["DXGI_ERROR_DEVICE", "DXGI_ERROR_DRIVER", "ne répond plus"]
            .iter()
            .any(|m| e.contains(m))
    })
}

/// La carte n'a ni calculé ni relu faux.
fn sans_faute(s: &Stabilite) -> bool {
    [
        s.ecarts_calcul,
        s.ecarts_tenseurs,
        s.mots_faux,
        s.ecarts_calcul_transitions,
        s.mots_faux_transitions,
    ]
    .iter()
    .all(|fautes| *fautes == 0)
}

/// Le banc s'est fermé sans écrire son rapport.
fn muet(rapport: &Rapport) -> bool {
    *rapport == Rapport::lire("")
}

/// Le pilote a-t-il planté pendant l'étape ? Un banc fermé sans rien dire n'a pas de dernier relevé sûr : tout incident
/// noté depuis le début compte alors.
#[must_use]
pub fn plantage_pendant(rapport: &Rapport, incidents: &[Incident], dernier_releve: OffsetDateTime) -> bool {
    if muet(rapport) {
        !incidents.is_empty()
    } else {
        plantage(incidents, dernier_releve)
    }
}

/// Juge une étape. L'arrêt demandé par la personne n'est pas un échec : l'étape est « non testée ».
#[must_use]
pub fn juger(etape: Etape, execution: &Execution) -> Ligne {
    let mut ligne = juger_le_rapport(etape, execution);
    let s = &execution.statistiques;
    if s.secondes_actives > 0 {
        let watts = s
            .puissance_moyenne
            .map(|w| format!(", {w:.0} W en moyenne"))
            .unwrap_or_default();
        ligne.complements.push(format!(
            "Carte : {:.0} MHz en moyenne{watts}, {} °C au plus.",
            s.frequence_moyenne, s.temperature_max
        ));
    }
    let rapport = &execution.rapport;
    if muet(rapport) {
        // Son erreur suppose un plantage du pilote : ici, c'est le journal de Windows qui tranche.
        return ligne;
    }
    for texte in rapport.remarques.iter().chain(&rapport.erreurs) {
        if *texte != ligne.detail {
            ligne.complements.push(texte.clone());
        }
    }
    ligne
}

/// Sous cette part du débit de départ, la mémoire vidéo n'a pas retrouvé sa vitesse : le seuil du banc.
const DEBIT_RETROUVE: f64 = 0.97;

/// Un débit en baisse vient de la chauffe, ou d'un autre programme qui se sert de la carte : un second passage, joué
/// aussitôt, les départage.
#[must_use]
pub fn a_refaire(etape: Etape, execution: &Execution) -> bool {
    etape == Etape::Memoire
        && juger(etape, execution).verdict == Verdict::ASurveiller
        && debit_au_depart(execution).is_some()
}

fn debit_au_depart(execution: &Execution) -> Option<f64> {
    execution.rapport.stabilite.as_ref()?.bande_passante_debut_go_s
}

/// Juge la mémoire vidéo sur ses deux passages. Une carte encore chaude qui retrouve son débit de départ n'a pas de
/// défaut ; un débit qui reste bas se signale, même s'il ne baisse plus.
#[must_use]
pub fn rejuger(premiere: &Execution, seconde: &Execution) -> Ligne {
    let avant = juger(Etape::Memoire, premiere);
    let mut ligne = juger(Etape::Memoire, seconde);
    if ligne.verdict == Verdict::NonTeste {
        return avant;
    }
    let maintenant = seconde
        .rapport
        .stabilite
        .as_ref()
        .and_then(|s| s.bande_passante_lecture_mediane_go_s);
    if ligne.verdict == Verdict::Reussi
        && let (Some(depart), Some(maintenant)) = (debit_au_depart(premiere), maintenant)
    {
        if maintenant >= depart * DEBIT_RETROUVE {
            ligne.detail.push_str(
                " Une baisse au premier passage a disparu au second : un autre programme a pu se servir de la carte.",
            );
        } else {
            let mots = format!(
                "Débit resté plus bas qu'au départ au second passage : {depart:.0} Go/s, puis {maintenant:.0} Go/s. Un \
                 autre programme qui se sert de la carte peut suffire ; sinon, signe possible d'erreurs corrigées par \
                 renvoi (GDDR6X)."
            );
            ligne = Ligne {
                complements: ligne.complements,
                ..Ligne::nouvelle(Etape::Memoire, Verdict::ASurveiller, mots)
            };
        }
    }
    ligne
        .complements
        .push(format!("Premier passage : {}", avant.detail));
    ligne
}

fn juger_le_rapport(etape: Etape, execution: &Execution) -> Ligne {
    let rapport = &execution.rapport;
    let premiere_erreur = rapport.erreurs.first().cloned();
    if rapport.interrompu() {
        return Ligne::non_testee(etape, "Arrêté avant la fin.");
    }
    if execution.plantage || pilote_parti(rapport) {
        return Ligne::nouvelle(
            etape,
            Verdict::PiloteArrete,
            premiere_erreur.unwrap_or_else(|| {
                "Windows a noté un plantage du pilote NVIDIA pendant ce contrôle.".to_owned()
            }),
        );
    }
    if muet(rapport) {
        return Ligne::nouvelle(
            etape,
            Verdict::BancEnPanne,
            "Le banc d'essai s'est fermé sans rien dire, et Windows n'a noté aucun plantage du pilote.",
        );
    }
    if !rapport.termine() {
        return Ligne::nouvelle(
            etape,
            Verdict::BancEnPanne,
            premiere_erreur.unwrap_or_else(|| "Le banc d'essai n'a pas dit pourquoi.".to_owned()),
        );
    }
    if etape == Etape::Rendu {
        return juger_le_rendu(execution);
    }
    let Some(s) = &rapport.stabilite else {
        return Ligne::nouvelle(
            etape,
            Verdict::BancEnPanne,
            "Le banc d'essai n'a rendu aucun verdict.",
        );
    };
    if etape == Etape::AutoControle {
        return if rapport.auto_controle_reussi() {
            Ligne::nouvelle(
                etape,
                Verdict::Reussi,
                "Les erreurs faites exprès ont toutes été retrouvées.",
            )
        } else {
            Ligne::nouvelle(etape, Verdict::BancEnPanne, raisons(&s.raisons))
        };
    }
    if let Some(pourquoi) = &s.tenseurs_non_testes {
        return Ligne::non_testee(etape, pourquoi);
    }
    match s.statut.as_str() {
        // Le contrôle s'est arrêté en route (mémoire refusée, par exemple) : la carte n'a pas calculé faux pour autant.
        "echec" if !rapport.erreurs.is_empty() && sans_faute(s) => {
            Ligne::nouvelle(etape, Verdict::BancEnPanne, raisons(&rapport.erreurs))
        }
        "echec" => Ligne::nouvelle(etape, Verdict::CarteInstable, raisons(&s.raisons)),
        "attention" => Ligne::nouvelle(etape, Verdict::ASurveiller, raisons(&s.avertissements)),
        "reussi" => {
            let detail = match etape {
                Etape::Memoire => {
                    let debit = s
                        .bande_passante_lecture_mediane_go_s
                        .map(|d| format!(" à {d:.0} Go/s"))
                        .unwrap_or_default();
                    format!("{} passes{debit}, aucune donnée fausse.", s.passes)
                }
                Etape::Tenseurs => format!("{} exécutions, aucune erreur.", s.executions_tenseurs),
                Etape::Transitions => format!(
                    "{} cycles entre repos et charge, aucune erreur.",
                    s.cycles_transitions
                ),
                _ => format!("{} exécutions, aucune erreur.", s.executions_calcul),
            };
            Ligne::nouvelle(etape, Verdict::Reussi, detail)
        }
        _ => Ligne::nouvelle(
            etape,
            Verdict::BancEnPanne,
            "Le verdict du banc d'essai est illisible.",
        ),
    }
}

fn juger_le_rendu(execution: &Execution) -> Ligne {
    let rapport = &execution.rapport;
    let Some(passe) = rapport.passe().filter(|p| p.fps_moyen > 0.0) else {
        return Ligne::nouvelle(
            Etape::Rendu,
            Verdict::BancEnPanne,
            "Aucune image n'a été mesurée.",
        );
    };
    if rapport.erreurs_de_calcul() {
        return Ligne::nouvelle(
            Etape::Rendu,
            Verdict::CarteInstable,
            format!(
                "{} image(s) de contrôle fausse(s) sur {}.",
                passe.erreurs_calcul, passe.verifications
            ),
        );
    }
    let images = format!("{:.0} images par seconde", passe.fps_moyen);
    if rapport.mesure_en_arriere_plan() {
        return Ligne::nouvelle(
            Etape::Rendu,
            Verdict::ASurveiller,
            format!(
                "{images}, mais une autre fenêtre est restée devant : le pilote a pu brider le banc. Refais le test et \
                 clique sur l'écran si le banc te le demande."
            ),
        );
    }
    Ligne::nouvelle(
        Etape::Rendu,
        Verdict::Reussi,
        format!("{images}, {} images contrôlées sans erreur.", passe.verifications),
    )
}

fn raisons(textes: &[String]) -> String {
    if textes.is_empty() {
        "Le banc d'essai n'a pas dit pourquoi.".to_owned()
    } else {
        textes.join(" ")
    }
}

/// D'où vient le problème, s'il y en a un.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Conclusion {
    Reussi,
    ASurveiller,
    Arrete,
    Carte,
    Pilote,
    Banc,
}

/// Le bilan montré par la page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    pub conclusion: Conclusion,
    pub titre: &'static str,
    /// Ce que ça veut dire, et quoi faire.
    pub explication: &'static str,
    pub lignes: Vec<Ligne>,
}

impl Bilan {
    /// `arrete` : la personne a coupé le test ; ce qui a été vu avant compte quand même.
    #[must_use]
    pub fn de(lignes: Vec<Ligne>, arrete: bool) -> Self {
        let a = |verdict| lignes.iter().any(|l| l.verdict == verdict);
        let conclusion = if a(Verdict::PiloteArrete) {
            Conclusion::Pilote
        } else if a(Verdict::BancEnPanne) {
            Conclusion::Banc
        } else if a(Verdict::CarteInstable) {
            Conclusion::Carte
        } else if arrete {
            Conclusion::Arrete
        } else if a(Verdict::ASurveiller) {
            Conclusion::ASurveiller
        } else {
            Conclusion::Reussi
        };
        let (titre, explication) = match conclusion {
            Conclusion::Reussi => (
                "Le banc d'essai fonctionne",
                "Si l'assistant a un problème, il ne vient pas du banc. Ce test court ne valide pas un réglage : la \
                 validation de l'assistant dure 15 minutes.",
            ),
            Conclusion::ASurveiller => (
                "Le banc d'essai fonctionne, avec une réserve",
                "Ferme les autres programmes qui se servent de la carte, puis refais le test sans toucher au PC.",
            ),
            Conclusion::Arrete => (
                "Test arrêté avant la fin",
                "Les contrôles non faits ne disent rien.",
            ),
            Conclusion::Carte => (
                "Le banc fonctionne, mais ta carte fait des erreurs",
                "Son réglage actuel n'est pas stable. Remets-la d'origine (onglet Curseurs, ou l'outil qui l'a réglée), \
                 puis refais le test.",
            ),
            Conclusion::Pilote => (
                "Le pilote NVIDIA s'est arrêté pendant le test",
                "Un réglage trop poussé en est la cause la plus courante. Remets ta carte d'origine, puis refais le test ; \
                 s'il s'arrête encore, copie le rapport.",
            ),
            Conclusion::Banc => (
                "Le banc d'essai a un problème",
                "Copie le rapport : il dit quel contrôle a échoué, et pourquoi.",
            ),
        };
        Self {
            conclusion,
            titre,
            explication,
            lignes,
        }
    }
}

/// Ce que le rapport dit du PC, sans rien d'identifiant.
pub struct Entete<'a> {
    pub quand: OffsetDateTime,
    pub version_appli: &'a str,
    pub carte: &'a str,
    pub pilote: &'a str,
    pub windows: &'a str,
    /// Le réglage de la carte pendant le test.
    pub reglage: Option<&'a str>,
    pub definition: u32,
    /// Les programmes qui gardaient beaucoup de mémoire vidéo.
    pub memoire_occupee: &'a [String],
}

/// Le rapport à copier, en Markdown.
#[must_use]
pub fn rapport(entete: &Entete<'_>, bilan: &Bilan) -> String {
    let q = entete.quand;
    let occupee = if entete.memoire_occupee.is_empty() {
        "aucun programme lourd".to_owned()
    } else {
        entete.memoire_occupee.join(", ")
    };
    let mut lignes = vec![
        "# Test du banc d'essai GPU d'Aria Cockpit".to_owned(),
        String::new(),
        format!("**{}.** {}", bilan.titre, bilan.explication),
        String::new(),
        format!(
            "- Fait le {:02}/{:02}/{:04} à {:02}:{:02}, Aria Cockpit {}",
            q.day(),
            u8::from(q.month()),
            q.year(),
            q.hour(),
            q.minute(),
            entete.version_appli
        ),
        format!("- Carte : {}, pilote {}", entete.carte, entete.pilote),
        format!("- Windows : {}", entete.windows),
        format!("- Réglage en place : {}", entete.reglage.unwrap_or("illisible")),
        format!("- Rendu en {}p, qualité Ultra", entete.definition),
        format!("- Mémoire vidéo occupée au départ : {occupee}"),
    ];
    for ligne in &bilan.lignes {
        lignes.push(String::new());
        lignes.push(format!("## {} : {}", ligne.nom, ligne.libelle));
        lignes.push(String::new());
        lignes.push(ligne.detail.clone());
        lignes.extend(ligne.complements.iter().map(|c| format!("- {c}")));
    }
    lignes.push(String::new());
    lignes.join("\n")
}

#[cfg(test)]
mod tests {
    use aria_pc::incidents::Genre;
    use time::macros::datetime;

    use super::super::banc::Passe as PasseDuBanc;
    use super::super::mesure::Statistiques;
    use super::*;

    fn stabilite(statut: &str) -> Stabilite {
        Stabilite {
            statut: statut.to_owned(),
            executions_calcul: 400,
            ..Stabilite::default()
        }
    }

    fn controle(stabilite: Stabilite) -> Execution {
        Execution {
            rapport: Rapport {
                stabilite: Some(stabilite),
                ..Rapport::termine_vide()
            },
            ..Execution::default()
        }
    }

    fn rendu(passe: PasseDuBanc) -> Execution {
        Execution {
            rapport: Rapport {
                resultats: vec![passe],
                ..Rapport::termine_vide()
            },
            ..Execution::default()
        }
    }

    fn en_erreur(pourquoi: &str) -> Execution {
        Execution {
            rapport: Rapport::manquant(pourquoi),
            ..Execution::default()
        }
    }

    #[test]
    fn le_vrai_banc_accepte_les_options_de_chaque_etape() {
        for etape in Etape::TOUTES {
            let options = etape.passe(1440).options();
            assert!(
                aria_banc::options::Options::lire(&options).is_ok(),
                "{} : {options:?}",
                etape.nom()
            );
        }
        assert_eq!(duree_totale(), 119);
    }

    #[test]
    fn un_controle_reussi_donne_son_chiffre() {
        let ligne = juger(Etape::Calcul, &controle(stabilite("reussi")));
        assert_eq!(ligne.verdict, Verdict::Reussi);
        assert_eq!(ligne.detail, "400 exécutions, aucune erreur.");
    }

    #[test]
    fn l_auto_controle_qui_ne_voit_pas_ses_erreurs_accuse_le_banc() {
        let vu = |statut| {
            juger(
                Etape::AutoControle,
                &controle(Stabilite {
                    auto_controle: true,
                    ..stabilite(statut)
                }),
            )
            .verdict
        };
        assert_eq!(vu("reussi"), Verdict::Reussi);
        assert_eq!(vu("echec"), Verdict::BancEnPanne);
    }

    #[test]
    fn un_calcul_faux_accuse_la_carte_pas_le_banc() {
        let ligne = juger(
            Etape::Calcul,
            &controle(Stabilite {
                ecarts_calcul: 3,
                raisons: vec!["Calcul : 3 résultats différents.".to_owned()],
                ..stabilite("echec")
            }),
        );
        assert_eq!(ligne.verdict, Verdict::CarteInstable);
        assert_eq!(Bilan::de(vec![ligne], false).conclusion, Conclusion::Carte);
        let image = juger(
            Etape::Rendu,
            &rendu(PasseDuBanc {
                fps_moyen: 100.0,
                verifications: 5,
                erreurs_calcul: 1,
                ..PasseDuBanc::default()
            }),
        );
        assert_eq!(image.verdict, Verdict::CarteInstable);
    }

    #[test]
    fn un_pilote_qui_lache_arrete_le_test() {
        let muet_et_note = Execution {
            rapport: Rapport::lire(""),
            plantage: true,
            ..Execution::default()
        };
        let note_par_windows = Execution {
            plantage: true,
            ..controle(stabilite("reussi"))
        };
        let mut arret = controle(Stabilite {
            raisons: vec!["Le test s'est arrêté.".to_owned()],
            ..stabilite("echec")
        });
        arret
            .rapport
            .erreurs
            .push("calcul vérifié : DXGI_ERROR_DEVICE_REMOVED.".to_owned());
        for execution in [muet_et_note, note_par_windows, arret] {
            let ligne = juger(Etape::Calcul, &execution);
            assert!(ligne.arrete_le_test(), "{ligne:?}");
            assert!(!ligne.detail.is_empty());
        }
    }

    #[test]
    fn un_banc_ferme_sans_rien_dire_n_accuse_pas_le_pilote_a_tort() {
        let muet = Rapport::lire("");
        let debut = datetime!(2026-12-25 9:05 +1);
        assert!(!plantage_pendant(&muet, &[], debut));
        let incident = Incident {
            le: datetime!(2026-12-25 9:06 +1),
            genre: Genre::ErreurDuPilote,
            evenements: 1,
            lignes: Vec::new(),
        };
        // Après le dernier relevé, une erreur simple ne compte que si le banc est mort.
        assert!(plantage_pendant(&muet, std::slice::from_ref(&incident), debut));
        assert!(!plantage_pendant(&Rapport::termine_vide(), &[incident], debut));
        let ligne = juger(
            Etape::AutoControle,
            &Execution {
                rapport: muet,
                ..Execution::default()
            },
        );
        assert_eq!(ligne.verdict, Verdict::BancEnPanne);
        assert!(ligne.detail.contains("aucun plantage du pilote"));
        assert!(ligne.complements.is_empty(), "{ligne:?}");
    }

    #[test]
    fn une_memoire_refusee_n_est_pas_un_plantage_du_pilote() {
        let mut execution = controle(stabilite("echec"));
        execution
            .rapport
            .erreurs
            .push("mémoire refusée (E_OUTOFMEMORY).".to_owned());
        let ligne = juger(Etape::Memoire, &execution);
        assert_eq!(ligne.verdict, Verdict::BancEnPanne);
        assert_eq!(ligne.detail, "mémoire refusée (E_OUTOFMEMORY).");
        // Des erreurs déjà vues, elles, accusent la carte.
        if let Some(s) = &mut execution.rapport.stabilite {
            s.mots_faux_transitions = 2;
        }
        let ligne = juger(Etape::Transitions, &execution);
        assert_eq!(ligne.verdict, Verdict::CarteInstable);
    }

    #[test]
    fn un_banc_absent_ou_muet_est_en_panne_avec_sa_raison() {
        let ligne = juger(
            Etape::Calcul,
            &en_erreur("Le banc d'essai n'a pas pu démarrer : refus."),
        );
        assert_eq!(ligne.verdict, Verdict::BancEnPanne);
        assert!(ligne.detail.contains("n'a pas pu démarrer"));
        // La raison n'est pas redite dans le rapport.
        assert!(ligne.complements.is_empty());
        let sans_verdict = Execution {
            rapport: Rapport::termine_vide(),
            ..Execution::default()
        };
        assert_eq!(juger(Etape::Memoire, &sans_verdict).verdict, Verdict::BancEnPanne);
        assert_eq!(juger(Etape::Rendu, &sans_verdict).verdict, Verdict::BancEnPanne);
        assert_eq!(
            juger(Etape::Calcul, &controle(stabilite("?"))).verdict,
            Verdict::BancEnPanne
        );
    }

    #[test]
    fn des_coeurs_tensor_absents_ne_sont_pas_un_echec() {
        let ligne = juger(
            Etape::Tenseurs,
            &controle(Stabilite {
                tenseurs_non_testes: Some("carte sans cœurs Tensor".to_owned()),
                ..stabilite("attention")
            }),
        );
        assert_eq!(ligne.verdict, Verdict::NonTeste);
        assert_eq!(Bilan::de(vec![ligne], false).conclusion, Conclusion::Reussi);
    }

    #[test]
    fn une_baisse_de_la_memoire_se_confirme_par_un_second_passage() {
        let passage = |statut: &str, depart: f64, debit: f64| {
            controle(Stabilite {
                avertissements: vec!["Bande passante en baisse".to_owned()],
                bande_passante_debut_go_s: Some(depart),
                bande_passante_lecture_mediane_go_s: Some(debit),
                ..stabilite(statut)
            })
        };
        // Les débits relevés au bac le 25 décembre 2026, un autre programme occupant la carte.
        let premier = passage("attention", 597.0, 520.0);
        assert!(a_refaire(Etape::Memoire, &premier));
        assert!(!a_refaire(Etape::Calcul, &premier));
        assert!(!a_refaire(Etape::Memoire, &passage("reussi", 597.0, 597.0)));

        let retrouve = rejuger(&premier, &passage("reussi", 611.0, 611.0));
        assert_eq!(retrouve.verdict, Verdict::Reussi);
        assert!(retrouve.detail.contains("a disparu au second"));
        assert!(
            retrouve
                .complements
                .iter()
                .any(|c| c.starts_with("Premier passage : "))
        );

        // Chaude dès le départ, la carte ne baisse plus, mais reste lente : cela ne passe pas pour un succès.
        let reste_lent = rejuger(&premier, &passage("reussi", 460.0, 455.0));
        assert_eq!(reste_lent.verdict, Verdict::ASurveiller);
        assert!(reste_lent.detail.contains("597 Go/s, puis 455 Go/s"));

        let encore = rejuger(&premier, &passage("attention", 600.0, 540.0));
        assert_eq!(encore.verdict, Verdict::ASurveiller);

        let mut arrete = passage("reussi", 611.0, 611.0);
        "interrompu".clone_into(&mut arrete.rapport.statut);
        assert_eq!(rejuger(&premier, &arrete).verdict, Verdict::ASurveiller);
    }

    #[test]
    fn un_rendu_en_arriere_plan_est_a_surveiller() {
        let passe = |arriere_plan_s| PasseDuBanc {
            secondes: 20.0,
            fps_moyen: 136.9,
            verifications: 6,
            arriere_plan_s,
            ..PasseDuBanc::default()
        };
        assert_eq!(
            juger(Etape::Rendu, &rendu(passe(12.0))).verdict,
            Verdict::ASurveiller
        );
        let devant = juger(Etape::Rendu, &rendu(passe(0.0)));
        assert_eq!(devant.verdict, Verdict::Reussi);
        assert_eq!(
            devant.detail,
            "137 images par seconde, 6 images contrôlées sans erreur."
        );
    }

    #[test]
    fn un_arret_demande_n_est_pas_un_echec_mais_garde_ce_qui_a_ete_vu() {
        let coupe = Execution {
            rapport: Rapport {
                statut: "interrompu".to_owned(),
                ..Rapport::default()
            },
            ..Execution::default()
        };
        let ligne = juger(Etape::Memoire, &coupe);
        assert_eq!(ligne.verdict, Verdict::NonTeste);
        assert_eq!(
            Bilan::de(vec![ligne.clone()], true).conclusion,
            Conclusion::Arrete
        );
        let panne = juger(Etape::Calcul, &en_erreur("Option refusée."));
        assert_eq!(Bilan::de(vec![panne, ligne], true).conclusion, Conclusion::Banc);
    }

    #[test]
    fn le_rapport_dit_la_carte_les_chiffres_et_les_remarques() {
        let mut execution = controle(stabilite("reussi"));
        execution
            .rapport
            .remarques
            .push("Contrôle de stabilité : rien.".to_owned());
        execution.statistiques = Statistiques {
            secondes_actives: 15,
            frequence_moyenne: 2700.0,
            puissance_moyenne: Some(289.6),
            temperature_max: 64,
            ..Statistiques::default()
        };
        let bilan = Bilan::de(vec![juger(Etape::Calcul, &execution)], false);
        let texte = rapport(
            &Entete {
                quand: datetime!(2026-12-25 9:05 +1),
                version_appli: "0.33.0",
                carte: "NVIDIA GeForce RTX 4080 SUPER",
                pilote: "621.40",
                windows: "Windows 11",
                reglage: None,
                definition: 1440,
                memoire_occupee: &["llama-server (10,5 Go)".to_owned()],
            },
            &bilan,
        );
        for attendu in [
            "**Le banc d'essai fonctionne.**",
            "Fait le 25/12/2026 à 09:05, Aria Cockpit 0.33.0",
            "RTX 4080 SUPER, pilote 621.40",
            "Réglage en place : illisible",
            "llama-server (10,5 Go)",
            "## Calcul vérifié : Réussi",
            "- Carte : 2700 MHz en moyenne, 290 W en moyenne, 64 °C au plus.",
            "- Contrôle de stabilité : rien.",
        ] {
            assert!(texte.contains(attendu), "« {attendu} » manque dans :\n{texte}");
        }
    }
}
