use std::collections::VecDeque;

use time::macros::datetime;

use super::super::banc::Passe as PasseDuBanc;
use super::super::ecran::Avancement;
use super::*;

/// Ce que le faux banc répond à une passe, d'après le réglage posé.
type Banc = Box<dyn FnMut(&Passe, EtatGpu) -> Execution>;

struct Faux {
    banc: Banc,
    poses: Vec<EtatGpu>,
    passes: Vec<Passe>,
    reponses: VecDeque<Choix>,
    ecrans: Vec<Ecran>,
    /// Les écrans montrés pendant les passes.
    en_cours: Vec<Ecran>,
    equilibre: Option<Equilibre>,
    rapports: Vec<Passage>,
    overclock: Overclock,
    /// Abandon demandé après ce nombre de passes.
    abandon_apres: Option<usize>,
    /// Le pilote refuse tout décalage au-delà.
    refuse_au_dela: Option<i32>,
    /// La marque d'interruption, telle qu'elle est sur le disque.
    marque: Option<EtatGpu>,
    /// Le pilote ne répond plus après ce nombre de réglages acceptés.
    refuse_apres: Option<usize>,
}

fn limites() -> Limites {
    Limites {
        puissance_min_mw: 150_000,
        puissance_max_mw: 370_000,
        puissance_usine_mw: 320_000,
        frequence_min: 210,
        frequence_max: 3105,
        coeur_min: -300,
        coeur_max: 300,
        memoire_min: -500,
        memoire_max: 1500,
        plafond_possible: true,
        puissance_reglable: true,
    }
}

fn usine() -> EtatGpu {
    EtatGpu {
        puissance_mw: 320_000,
        ..EtatGpu::default()
    }
}

fn contexte(equilibre: Option<Equilibre>) -> Contexte {
    Contexte {
        limites: limites(),
        identite: Identite {
            nom: "RTX d'essai".to_owned(),
            uuid: "GPU-essai".to_owned(),
            pilote: "621.40".to_owned(),
        },
        avant: usine(),
        reglage_d_aria: false,
        equilibre,
        definition: 1440,
        demarrage_possible: true,
    }
}

fn termine(stabilite: Option<Stabilite>) -> Rapport {
    Rapport {
        statut: "terminé".to_owned(),
        stabilite,
        ..Rapport::default()
    }
}

fn mesure_stable() -> Statistiques {
    Statistiques {
        secondes: 120,
        secondes_actives: 118,
        charge_moyenne: 99.0,
        temperature_moyenne: 63.0,
        temperature_max: 65,
        frequence_moyenne: 2700.0,
        frequence_p90: 2739.0,
        puissance_moyenne: Some(280.0),
        ..Statistiques::default()
    }
}

/// Un banc où tout tient.
fn tout_tient(passe: &Passe, etat: EtatGpu) -> Execution {
    let rapport = match *passe {
        Passe::Controle { controle, .. } => termine(Some(Stabilite {
            auto_controle: controle == Controle::AutoControle,
            statut: "reussi".to_owned(),
            executions_calcul: if controle == Controle::Memoire { 0 } else { 200 },
            passes: if controle == Controle::Memoire { 6 } else { 0 },
            bande_passante_lecture_mediane_go_s: (controle == Controle::Memoire)
                .then(|| 600.0 + f64::from(etat.decalage_memoire) / 10.0),
            ..Stabilite::default()
        })),
        Passe::Rendu { secondes, .. } => Rapport {
            resultats: vec![PasseDuBanc {
                secondes: f64::from(secondes),
                fps_moyen: 100.0 + f64::from(etat.decalage_coeur) / 100.0,
                fps_median: 100.0,
                ..PasseDuBanc::default()
            }],
            ..termine(None)
        },
    };
    Execution {
        rapport,
        statistiques: mesure_stable(),
        plantage: false,
    }
}

/// Calculs faux dès ce décalage.
fn instable_des(seuil: i32) -> Banc {
    Box::new(move |passe, etat| {
        let mut execution = tout_tient(passe, etat);
        if matches!(
            passe,
            Passe::Controle {
                controle: Controle::Calcul,
                ..
            }
        ) && etat.decalage_coeur >= seuil
        {
            execution.rapport.stabilite = Some(Stabilite {
                statut: "echec".to_owned(),
                executions_calcul: 200,
                ecarts_calcul: 3,
                ..Stabilite::default()
            });
        }
        execution
    })
}

impl Faux {
    fn avec(banc: Banc) -> Self {
        Self {
            banc,
            poses: Vec::new(),
            passes: Vec::new(),
            reponses: VecDeque::new(),
            ecrans: Vec::new(),
            en_cours: Vec::new(),
            equilibre: None,
            rapports: Vec::new(),
            overclock: Overclock::Aucun,
            abandon_apres: None,
            refuse_au_dela: None,
            marque: None,
            refuse_apres: None,
        }
    }

    fn repond(mut self, reponses: &[Choix]) -> Self {
        self.reponses = reponses.iter().copied().collect();
        self
    }

    fn dernier_rapport(&self) -> &Passage {
        self.rapports.last().unwrap()
    }

    fn final_(&self) -> EtatGpu {
        *self.poses.last().unwrap()
    }
}

impl Poste for Faux {
    fn appliquer(&mut self, etat: EtatGpu) -> Result<(), String> {
        // La marque précède toute écriture.
        assert!(self.marque.is_some(), "carte touchée sans marque");
        if self.refuse_apres.is_some_and(|n| self.poses.len() >= n) {
            return Err("le pilote ne répond plus".to_owned());
        }
        if self.refuse_au_dela.is_some_and(|s| etat.decalage_coeur > s) {
            return Err("il faut les droits administrateur".to_owned());
        }
        self.poses.push(etat);
        Ok(())
    }

    fn executer(&mut self, passe: &Passe, ecran: Ecran) -> Execution {
        self.en_cours.push(ecran);
        self.passes.push(*passe);
        assert!(self.passes.len() < 200, "le déroulé tourne en rond");
        let etat = self.poses.last().copied().unwrap_or_default();
        (self.banc)(passe, etat)
    }

    fn demander(&mut self, ecran: Ecran) -> Choix {
        self.ecrans.push(ecran.clone());
        assert!(self.ecrans.len() < 100, "le déroulé redemande sans fin");
        // Sans réponse prévue : on termine, puis on garde jusqu'au redémarrage.
        let choix = self.reponses.pop_front().unwrap_or_else(|| {
            [Choix::Terminer, Choix::GarderJusquAuRedemarrage]
                .into_iter()
                .find(|c| ecran.propose(*c))
                .unwrap_or(Choix::Fermer)
        });
        assert!(ecran.propose(choix), "{choix:?} n'est pas proposé : {ecran:?}");
        choix
    }

    fn abandon(&self) -> bool {
        self.abandon_apres.is_some_and(|n| self.passes.len() >= n)
    }

    fn overclock_nvidia(&mut self) -> Overclock {
        self.overclock.clone()
    }

    fn ouvrir_nvidia_app(&mut self) {}

    fn memoire_occupee(&mut self) -> Vec<String> {
        Vec::new()
    }

    fn maintenant(&self) -> OffsetDateTime {
        datetime!(2026-12-11 21:00 +1)
    }

    fn incidents_depuis(&mut self, _debut: OffsetDateTime) -> Vec<Incident> {
        Vec::new()
    }

    fn garder_equilibre(&mut self, equilibre: &Equilibre) -> Result<(), String> {
        self.equilibre = Some(equilibre.clone());
        Ok(())
    }

    fn ecrire_rapport(&mut self, passage: &Passage) {
        self.rapports.push(passage.clone());
    }

    fn ouvrir_le_rapport(&mut self) {}

    fn marquer(&mut self, avant: EtatGpu) -> Result<(), String> {
        self.marque = Some(avant);
        Ok(())
    }

    fn effacer_la_marque(&mut self) {
        self.marque = None;
    }

    fn garder_profil(&mut self, _etat: EtatGpu, _note: &str) -> Result<String, String> {
        Ok("Équilibre du 11/12".to_owned())
    }
}

#[test]
fn equilibre_va_jusqu_a_la_validation_et_garde_son_resultat() {
    let mut poste = Faux::avec(Box::new(tout_tient));
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    let retenu = poste.final_();
    assert_eq!(
        (
            retenu.plafond_mhz,
            retenu.decalage_coeur,
            retenu.decalage_memoire,
            retenu.au_demarrage
        ),
        (2730, 285, 750, false)
    );
    let garde = poste.equilibre.clone().unwrap();
    assert!(garde.validated && garde.found_offset);
    assert_eq!(garde.reglage(), Some(retenu));
    assert_eq!(
        (garde.bench_fps, garde.bench_definition),
        (Some(100.0), Some(1440))
    );
    // Les passes de la validation, dans l'ordre : rendu, tenseurs, transitions, calcul, mémoire.
    let fin: Vec<u32> = poste
        .passes
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(Passe::secondes)
        .collect();
    assert_eq!(fin, [900, 60, 120, 120, 120]);
    let rapport = poste.dernier_rapport();
    assert!(
        rapport.bilan().starts_with("Équilibre validé"),
        "{}",
        rapport.bilan()
    );
    let texte = rapport.texte("PC-ESSAI");
    assert!(
        texte.contains("Validation réussie") && texte.contains("== DÉROULÉ =="),
        "{texte}"
    );
    assert!(
        texte.contains("Mémoire : +1000 MHz est le plus haut palier passé"),
        "{texte}"
    );
    assert!(
        poste
            .ecrans
            .last()
            .is_some_and(|e| e.vue == Vue::Termine && !e.propose(Choix::Valider))
    );
}

#[test]
fn le_resultat_s_enregistre_une_fois_et_l_ecran_le_dit() {
    let mut poste = Faux::avec(Box::new(tout_tient)).repond(&[Choix::EnregistrerProfil]);
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    let [.., avant, apres] = poste.ecrans.as_slice() else {
        panic!("deux écrans attendus");
    };
    assert!(avant.propose(Choix::EnregistrerProfil) && avant.detail.contains("Mes profils"));
    assert!(
        apres.detail.contains("Enregistré dans « Mes profils »")
            && apres.detail.contains("Équilibre du 11/12"),
        "{}",
        apres.detail
    );
    // Enregistrer ne décide pas du reste : les autres choix sont toujours là.
    assert!(!apres.propose(Choix::EnregistrerProfil));
    assert!(apres.propose(Choix::GarderJusquAuRedemarrage) && apres.propose(Choix::ToutAnnuler));
}

#[test]
fn un_calcul_faux_rejette_le_palier_sans_rendu() {
    let mut poste = Faux::avec(instable_des(200));
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    assert_eq!(poste.final_().decalage_coeur, 175);
    // Auto-contrôle, départ, puis 100 (calcul et rendu), 200 (calcul seul), 130…
    let genres: Vec<bool> = poste
        .passes
        .iter()
        .take(6)
        .map(|p| matches!(p, Passe::Rendu { .. }))
        .collect();
    assert_eq!(genres, [false, true, false, true, false, false]);
    let texte = poste.dernier_rapport().texte("PC");
    assert!(
        texte.contains("+200 MHz a échoué (calculs faux à pleine puissance)"),
        "{texte}"
    );
}

#[test]
fn un_auto_controle_rate_laisse_juger_le_seul_rendu() {
    let mut poste = Faux::avec(Box::new(|passe, etat| {
        let mut execution = tout_tient(passe, etat);
        if matches!(
            passe,
            Passe::Controle {
                controle: Controle::AutoControle,
                ..
            }
        ) {
            execution.rapport = Rapport::manquant("CUDA indisponible.");
        }
        execution
    }));
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    let controles = poste
        .passes
        .iter()
        .filter(|p| matches!(p, Passe::Controle { .. }))
        .count();
    assert_eq!(controles, 1);
    assert!(
        poste
            .dernier_rapport()
            .notes
            .iter()
            .any(|n| n.contains("CUDA indisponible"))
    );
}

#[test]
fn abandonner_remet_le_reglage_d_avant_et_sa_tache() {
    let mut poste = Faux::avec(Box::new(tout_tient));
    poste.abandon_apres = Some(4);
    let mut c = contexte(None);
    c.avant = EtatGpu {
        decalage_coeur: 60,
        au_demarrage: true,
        ..usine()
    };
    derouler(&mut poste, &c, Objectif::Equilibre);
    assert_eq!(poste.final_(), c.avant);
    assert_eq!(poste.passes.len(), 4);
    let rapport = poste.dernier_rapport();
    assert!(
        rapport.interrompu && rapport.issue.starts_with("Assistant abandonné (Palier 1)"),
        "{}",
        rapport.issue
    );
    // Aucun palier d'essai n'est reposé au démarrage.
    assert!(poste.poses.iter().rev().skip(1).all(|e| !e.au_demarrage));
}

#[test]
fn un_refus_du_pilote_arrete_tout_et_le_dit() {
    let mut poste = Faux::avec(Box::new(tout_tient));
    poste.refuse_au_dela = Some(0);
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    assert_eq!(poste.final_(), usine());
    let dernier = poste.ecrans.last().unwrap();
    assert_eq!(dernier.titre, "ASSISTANT INTERROMPU");
    assert!(dernier.texte.contains("droits administrateur"));
    assert!(poste.dernier_rapport().interrompu);
}

fn equilibre_enregistre(resultat: &str) -> Equilibre {
    Equilibre {
        at: "2026-12-01T20:00:00+01:00".to_owned(),
        gpu_uuid: "GPU-essai".to_owned(),
        result: resultat.to_owned(),
        baseline: mesure_stable(),
        bench_fps: Some(100.0),
        bench_definition: Some(1440),
        result_stats: Some(mesure_stable()),
        result_fps: Some(101.0),
        validated: true,
        ..Equilibre::default()
    }
}

#[test]
fn un_equilibre_hors_bornes_n_atteint_jamais_la_carte() {
    for resultat in ["p=320000;c=2700;o=5000;m=0;b=0", "p=900000;c=0;o=0;m=0;b=0"] {
        for objectif in [Objectif::Economie, Objectif::Performance] {
            let mut poste = Faux::avec(Box::new(tout_tient));
            derouler(
                &mut poste,
                &contexte(Some(equilibre_enregistre(resultat))),
                objectif,
            );
            assert!(poste.poses.is_empty() && poste.passes.is_empty());
            assert_eq!(poste.ecrans.last().unwrap().texte, "Refais d'abord Équilibre");
        }
    }
}

#[test]
fn une_definition_inconnue_n_atteint_pas_le_banc() {
    let mut record = equilibre_enregistre("p=320000;c=2550;o=230;m=0;b=0");
    record.bench_definition = Some(999_999);
    let mut poste =
        Faux::avec(Box::new(tout_tient)).repond(&[Choix::Oui, Choix::Non, Choix::Oui, Choix::Oui]);
    derouler(&mut poste, &contexte(Some(record)), Objectif::Economie);
    assert!(
        poste
            .passes
            .iter()
            .all(|p| !matches!(p, Passe::Rendu { definition, .. } if *definition != 1440))
    );
}

#[test]
fn economie_demande_a_chaque_palier_puis_propose_les_watts() {
    let record = equilibre_enregistre("p=320000;c=2550;o=230;m=250;b=0");
    // Un « oui », un « non », puis « oui » deux fois : la recherche s'arrête après son affinage.
    let mut poste =
        Faux::avec(Box::new(tout_tient)).repond(&[Choix::Oui, Choix::Non, Choix::Oui, Choix::Oui]);
    derouler(&mut poste, &contexte(Some(record)), Objectif::Economie);
    let questions = poste.ecrans.iter().filter(|e| e.vue == Vue::Question).count();
    assert!(questions >= 3, "{questions}");
    assert!(poste.final_().plafond_mhz < 2550);
    assert_eq!(poste.final_().decalage_coeur, 230);
    // Économie ne réécrit jamais le résultat d'Équilibre.
    assert!(poste.equilibre.is_none());
    let fin = poste.ecrans.last().unwrap();
    assert!(
        fin.propose(Choix::RetourEquilibre) && fin.propose(Choix::Valider),
        "{fin:?}"
    );
}

#[test]
fn performance_qui_ne_vaut_pas_le_coup_conseille_equilibre() {
    let record = equilibre_enregistre("p=320000;c=2550;o=230;m=0;b=0");
    let mut poste = Faux::avec(Box::new(|passe, etat| {
        let mut execution = tout_tient(passe, etat);
        execution.statistiques.puissance_moyenne = Some(360.0);
        execution
    }))
    // La mémoire n'est pas testée, puis retour à Équilibre.
    .repond(&[Choix::Terminer, Choix::RetourEquilibre]);
    derouler(&mut poste, &contexte(Some(record)), Objectif::Performance);
    let fin = poste.ecrans.last().unwrap();
    assert_eq!(fin.boutons[0].choix, Choix::RetourEquilibre);
    assert!(
        fin.avis
            .as_ref()
            .is_some_and(|a| a.titre.starts_with("Ne vaut pas le coup"))
    );
    assert_eq!(
        (poste.final_().plafond_mhz, poste.final_().decalage_coeur),
        (2550, 230)
    );
}

#[test]
fn un_overclock_de_nvidia_app_bloque_avant_toute_ecriture() {
    let mut poste =
        Faux::avec(Box::new(tout_tient)).repond(&[Choix::OuvrirNvidia, Choix::Verifier, Choix::Fermer]);
    poste.overclock = Overclock::Actif("Overclock automatique activé".to_owned());
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    assert!(poste.poses.is_empty() && poste.passes.is_empty() && poste.rapports.is_empty());
}

#[test]
fn une_mesure_en_arriere_plan_se_refait_sans_rien_juger() {
    let mut deja = false;
    let mut poste = Faux::avec(Box::new(move |passe, etat| {
        let mut execution = tout_tient(passe, etat);
        if matches!(passe, Passe::Rendu { .. }) && !deja {
            deja = true;
            execution.rapport.resultats[0].arriere_plan_s = 60.0;
        }
        execution
    }))
    .repond(&[Choix::Refaire]);
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    assert_eq!(poste.ecrans[0].boutons.len(), 2);
    assert!(poste.ecrans[0].texte.contains("en arrière-plan"));
    assert_eq!(poste.final_().decalage_coeur, 285);
}

#[test]
fn des_images_plafonnees_font_monter_la_definition() {
    let mut poste = Faux::avec(Box::new(|passe, etat| {
        let mut execution = tout_tient(passe, etat);
        if matches!(passe, Passe::Rendu { definition: 1440, .. }) {
            execution.rapport.resultats[0].plafond = Some("V-Sync".to_owned());
        }
        execution
    }));
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    assert_eq!(poste.equilibre.as_ref().unwrap().bench_definition, Some(2160));
}

#[test]
fn la_marque_ne_reste_que_si_la_carte_n_a_pas_retrouve_son_reglage() {
    // Au bout, abandon, refus dès la première écriture : plus de marque.
    let mut fin = Faux::avec(Box::new(tout_tient));
    derouler(&mut fin, &contexte(None), Objectif::Equilibre);
    let mut abandon = Faux::avec(Box::new(tout_tient));
    abandon.abandon_apres = Some(4);
    derouler(&mut abandon, &contexte(None), Objectif::Equilibre);
    let mut refus = Faux::avec(Box::new(tout_tient));
    refus.refuse_apres = Some(0);
    derouler(&mut refus, &contexte(None), Objectif::Equilibre);
    assert_eq!((fin.marque, abandon.marque, refus.marque), (None, None, None));
    // Le pilote cesse de répondre en route : le réglage d'avant reste à remettre.
    let mut perdu = Faux::avec(Box::new(tout_tient));
    perdu.refuse_apres = Some(2);
    derouler(&mut perdu, &contexte(None), Objectif::Equilibre);
    assert_eq!(perdu.marque, Some(usine()));
}

#[test]
fn le_demarrage_ne_se_propose_que_si_la_tache_peut_se_creer() {
    for possible in [true, false] {
        let mut poste = Faux::avec(Box::new(tout_tient));
        let mut c = contexte(None);
        c.demarrage_possible = possible;
        derouler(&mut poste, &c, Objectif::Equilibre);
        let fin = poste.ecrans.last().unwrap();
        assert_eq!(fin.propose(Choix::GarderAuDemarrage), possible);
        assert!(fin.propose(Choix::GarderJusquAuRedemarrage));
    }
}

#[test]
fn chaque_ecran_porte_le_parcours_et_les_resultats_deja_juges() {
    let mut poste = Faux::avec(instable_des(200));
    derouler(&mut poste, &contexte(None), Objectif::Equilibre);
    let fin = poste.ecrans.last().unwrap();
    assert_eq!((fin.mode, fin.avancement), ("Équilibre", Avancement::Fin));
    assert_eq!(
        (fin.resultats[0].verdict, fin.resultats[0].ton),
        ("référence", "reference")
    );
    assert!(fin.resultats[0].mesure.ends_with("FPS") && fin.resultats[0].watts == "280 W");
    for (verdict, ton) in [("refusé", "refus"), ("stable", "bon")] {
        assert!(
            fin.resultats.iter().any(|l| (l.verdict, l.ton) == (verdict, ton)),
            "{verdict}"
        );
    }
    assert!(fin.resultats.iter().any(|l| l.mesure.ends_with("Go/s")));
    assert!(
        fin.resultats
            .iter()
            .all(|l| (l.ton == "refus") != l.cause.is_empty())
    );
    assert!(
        poste
            .en_cours
            .iter()
            .all(|e| !e.phrase.is_empty() && e.reglage.contains(" W")),
        "chaque mesure dit ce qu'elle fait et avec quel réglage"
    );
}

#[test]
fn les_options_d_une_passe() {
    let rendu = Passe::Rendu {
        definition: 1440,
        secondes: 120,
    };
    assert_eq!(
        rendu.options(),
        ["--qualite", "ultra", "--def", "1440", "--duree", "125"]
    );
    let controle = Passe::Controle {
        controle: Controle::Memoire,
        secondes: 60,
        precedent: None,
    };
    assert_eq!(controle.options(), ["--vram", "--duree", "60"]);
}
