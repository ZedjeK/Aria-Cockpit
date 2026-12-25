//! L'assistant côté appli : un fil mène le déroulé de `aria-reglages` ; la page lit l'écran courant et répond par ses
//! boutons. Tout ce qui touche au PC passe par ici, rien ne se décide dans la page.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::droits::CarteConfiee;
use aria_coeur::donnees::Dossier;
use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::carte_gpu::Carte;
use aria_pc::incidents::{self, Incident};
use aria_pc::reglage_gpu::EtatGpu;
use aria_reglages::assistant::banc::{Rapport, definition_pour};
use aria_reglages::assistant::deroule::{Contexte, Execution, Overclock, Passe, Poste, derouler};
use aria_reglages::assistant::ecran::{Choix, Ecran, Vue};
use aria_reglages::assistant::equilibre::Equilibre;
use aria_reglages::assistant::interruption::{self, Interruption};
use aria_reglages::assistant::mesure::Echantillon;
use aria_reglages::assistant::mesurer::{AVANCE_DU_BANC, Annonce, Banc, Mesure, PREMIER_PLAN, plantage};
use aria_reglages::assistant::paliers::Objectif;
use aria_reglages::assistant::rapport::{Passage, nom_du_mode};
use aria_reglages::fichiers;
use aria_reglages::gpu::{Gpu, Moment, Reglages};
use aria_reglages::windows_gpu::CarteReelle;
use serde::Serialize;
use tauri::{AppHandle, Manager, State, UserAttentionType};
use time::OffsetDateTime;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

use crate::bandeau;

/// Ce que la page et le fil du déroulé se partagent.
struct Partage {
    en_cours: bool,
    /// Le banc sert à son test (`essai_du_banc`) : l'assistant ne peut pas le prendre.
    essai: bool,
    /// Change à chaque écran : une réponse à un écran dépassé ne compte pas.
    numero: u64,
    ecran: Option<Ecran>,
    /// Secondes relevées et secondes prévues de la mesure en cours.
    progres: Option<(u64, u64)>,
    reponse: Option<Sender<Choix>>,
    rapport: Option<PathBuf>,
    direct: Option<Direct>,
}

/// Ce que la carte dit à l'instant, pendant une passe.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Direct {
    pub temperature: Option<u32>,
    pub watts: Option<f64>,
    pub frequence: Option<u32>,
    pub charge: Option<u32>,
}

static PARTAGE: Mutex<Partage> = Mutex::new(Partage {
    en_cours: false,
    essai: false,
    numero: 0,
    ecran: None,
    progres: None,
    reponse: None,
    rapport: None,
    direct: None,
});
static ABANDON: AtomicBool = AtomicBool::new(false);
static ARRET: AtomicBool = AtomicBool::new(false);

fn partage() -> MutexGuard<'static, Partage> {
    PARTAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// L'assistant travaille-t-il ?
pub fn en_cours() -> bool {
    partage().en_cours
}

const ESSAI_EN_COURS: &str = "Le banc d'essai est en cours de test : attends la fin, ou annule-le.";

/// Pendant l'assistant ou le test du banc d'essai, rien d'autre ne règle le PC.
///
/// # Errors
/// L'assistant travaille, ou le banc d'essai se teste.
pub fn libre() -> Result<(), String> {
    let p = partage();
    if p.en_cours {
        Err("L'assistant travaille sur la carte : termine-le ou abandonne-le d'abord.".to_owned())
    } else if p.essai {
        Err(ESSAI_EN_COURS.to_owned())
    } else {
        Ok(())
    }
}

/// Ce qui empêche une mise à jour de l'appli, en quelques mots.
pub fn occupation() -> Option<String> {
    let p = partage();
    if p.en_cours {
        Some("l'assistant travaille sur la carte".to_owned())
    } else {
        p.essai.then(|| "le banc d'essai se teste".to_owned())
    }
}

/// Le banc d'essai est gardé pour son test, tant que ceci vit.
pub(crate) struct Essai(());

impl Drop for Essai {
    fn drop(&mut self) {
        partage().essai = false;
    }
}

/// Garde le banc d'essai pour son test.
///
/// # Errors
/// L'assistant travaille, ou un test tourne déjà.
pub(crate) fn garder_pour_un_essai() -> Result<Essai, String> {
    let mut p = partage();
    if p.en_cours {
        return Err("L'assistant travaille sur la carte : termine-le ou abandonne-le d'abord.".to_owned());
    }
    if p.essai {
        return Err(ESSAI_EN_COURS.to_owned());
    }
    p.essai = true;
    Ok(Essai(()))
}

fn montrer_l_ecran(ecran: Ecran, progres: Option<(u64, u64)>) -> u64 {
    let mut p = partage();
    p.numero += 1;
    p.ecran = Some(ecran);
    p.progres = progres;
    p.numero
}

/// Ce que le journal garde d'une passe du banc, pour comprendre après coup ce que l'assistant a vu.
pub(crate) fn resume_de_la_passe(passe: &Passe, rapport: &Rapport) -> String {
    let mut ligne = format!("banc {} : {}", passe.options().join(" "), rapport.statut);
    if let Some(rendu) = rapport.passe() {
        ligne.push_str(&format!(
            ", {:.1} FPS, {:.0} s en arrière-plan",
            rendu.fps_moyen, rendu.arriere_plan_s
        ));
        if rendu.plafond.is_some() {
            ligne.push_str(", images plafonnées");
        }
    }
    if let Some(premier_plan) = rapport.remarques.iter().find(|r| r.starts_with(PREMIER_PLAN)) {
        ligne.push_str(&format!(" ; {premier_plan}"));
    }
    if let Some(erreur) = rapport.erreurs.first() {
        ligne.push_str(&format!(" ({erreur})"));
    }
    ligne
}

/// Le banc d'essai du même exe, en attente de ses passes.
pub(crate) fn banc() -> Result<Banc, String> {
    Ok(Banc::nouveau(
        std::env::current_exe().map_err(|e| e.to_string())?,
        ["--banc", "--serveur"].map(str::to_owned).to_vec(),
    ))
}

/// Retire la fenêtre du banc et remet celle de l'appli devant.
pub(crate) fn rendre_l_ecran(app: &AppHandle, banc: &mut Banc) {
    banc.cacher(std::process::id());
    // Le temps que le banc se retire et nous laisse la main.
    std::thread::sleep(Duration::from_millis(200));
    if let Some(fenetre) = app.get_webview_window("principale") {
        // Sans le droit de passer devant, le signal fait clignoter la barre des tâches.
        let _ = fenetre.set_focus();
    }
}

/// La définition du rendu, d'après l'écran principal.
pub(crate) fn definition_de_l_ecran(app: &AppHandle) -> u32 {
    let hauteur = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1080, |m| m.size().height);
    definition_pour(hauteur)
}

/// Les incidents du pilote que Windows a notés depuis `debut`.
pub(crate) fn incidents_notes_depuis(debut: OffsetDateTime) -> Vec<Incident> {
    incidents::lire(1).into_iter().filter(|i| i.le >= debut).collect()
}

struct PosteReel {
    app: AppHandle,
    donnees: PathBuf,
    journal: Dossier,
    carte: CarteConfiee,
    releve: Carte,
    /// Le banc d'essai, ouvert à la première passe et gardé jusqu'à la fin.
    banc: Banc,
}

impl PosteReel {
    fn consigner(&self, texte: &str) {
        journal::consigner(&self.journal, "assistant", texte);
    }

    /// Une question ou la fin attendent : un son, la barre des tâches qui clignote et une ligne au journal. La personne
    /// est souvent ailleurs, le banc d'essai venant de lui prendre l'écran.
    /// La page de l'assistant repasse devant, après un rendu ou avant une question.
    fn montrer_la_page(&mut self) {
        rendre_l_ecran(&self.app, &mut self.banc);
    }

    fn signaler(&self, ecran: &Ecran) {
        self.consigner(&format!("à l'écran : {} : {}", ecran.titre, ecran.texte));
        // SAFETY : un son du système, aucun pointeur.
        #[allow(unsafe_code)]
        let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
        if let Some(fenetre) = self.app.get_webview_window("principale") {
            // Windows ne laisse pas passer devant : le bouton clignote jusqu'à ce qu'on y aille.
            let _ = fenetre.request_user_attention(Some(UserAttentionType::Critical));
        }
    }

    fn reglages(&self) -> Reglages<'_> {
        Reglages {
            gpu: &self.carte,
            donnees: &self.donnees,
        }
    }
}

impl Poste for PosteReel {
    fn appliquer(&mut self, etat: EtatGpu) -> Result<(), String> {
        let _seule = crate::optimisation::EN_COURS
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
        let moment = Moment {
            quand: aria_pc::diagnostic::maintenant(),
            ordinateur: &ordinateur,
        };
        let issue = self.reglages().appliquer(moment, &etat, true);
        if let Err(e) = &issue {
            self.consigner(&format!("réglage refusé : {} : {e}", etat.decrire()));
        }
        issue
    }

    fn executer(&mut self, passe: &Passe, ecran: Ecran) -> Execution {
        ARRET.store(false, Ordering::SeqCst);
        // L'abandon a pu être demandé juste avant que le drapeau d'arrêt soit remis.
        if ABANDON.load(Ordering::SeqCst) {
            return Execution::default();
        }
        let secondes = u64::from(passe.secondes());
        let etape = ecran.titre.clone();
        let numero = montrer_l_ecran(ecran, Some((0, secondes)));
        let avance = match passe {
            Passe::Rendu { .. } => AVANCE_DU_BANC,
            Passe::Controle { .. } => Duration::ZERO,
        };
        let rendu = matches!(passe, Passe::Rendu { .. });
        let options = passe.options();
        let debut = aria_pc::diagnostic::maintenant();
        let releve = &self.releve;
        let mesuree = self.banc.mesurer(
            &Mesure {
                options: &options,
                fenetre: rendu,
                avance,
                duree: Duration::from_secs(secondes),
                annoncer: &|annonce| match annonce {
                    Annonce::CliqueSurLeBanc => bandeau::clic(),
                    Annonce::Depart => {
                        bandeau::mesure(bandeau::ASSISTANT, &etape, avance.as_secs() + secondes, rendu);
                    }
                },
            },
            &mut || {
                let echantillon = Echantillon::de(releve.relever());
                partage().direct = Some(Direct {
                    temperature: echantillon.temperature,
                    watts: echantillon.puissance_w,
                    frequence: echantillon.frequence,
                    charge: echantillon.charge,
                });
                echantillon
            },
            &ARRET,
            &mut |faites| {
                let mut p = partage();
                if p.numero == numero {
                    p.progres = Some((faites, secondes));
                }
            },
        );
        let (rapport, statistiques) = (mesuree.rapport, mesuree.statistiques);
        if rendu {
            self.montrer_la_page();
        }
        // Ce que Windows note après le dernier relevé vient de la fin de la passe, pas du réglage.
        let plantage = plantage(&self.incidents_depuis(debut), debut + mesuree.dernier_releve);
        self.consigner(&resume_de_la_passe(passe, &rapport));
        Execution {
            rapport,
            statistiques,
            plantage,
        }
    }

    fn demander(&mut self, ecran: Ecran) -> Choix {
        self.signaler(&ecran);
        bandeau::attente(ecran.vue == Vue::Termine);
        // La question se lit et se répond dans l'appli.
        self.montrer_la_page();
        let (envoyer, recevoir): (Sender<Choix>, Receiver<Choix>) = mpsc::channel();
        {
            let mut p = partage();
            p.numero += 1;
            p.ecran = Some(ecran);
            p.progres = None;
            p.reponse = Some(envoyer);
        }
        if ABANDON.load(Ordering::SeqCst) {
            return Choix::ToutAnnuler;
        }
        // Le canal ne se ferme que si l'appli s'arrête : on abandonne.
        let choix = recevoir.recv().unwrap_or(Choix::ToutAnnuler);
        bandeau::cacher();
        choix
    }

    fn abandon(&self) -> bool {
        ABANDON.load(Ordering::SeqCst)
    }

    fn overclock_nvidia(&mut self) -> Overclock {
        match aria_pc::nvidia_app::lire() {
            Ok(Some(reglage)) => reglage.decrire().map_or(Overclock::Aucun, Overclock::Actif),
            Ok(None) => Overclock::Aucun,
            Err(e) => Overclock::Illisible(e),
        }
    }

    fn ouvrir_nvidia_app(&mut self) {
        // Par l'Explorateur : NVIDIA App n'a pas à hériter des droits de l'appli.
        if let Some(appli) = aria_pc::nvidia_app::appli() {
            crate::mon_pc::montrer(&appli);
        }
    }

    fn memoire_occupee(&mut self) -> Vec<String> {
        aria_pc::memoire_video::lire()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn maintenant(&self) -> OffsetDateTime {
        aria_pc::diagnostic::maintenant()
    }

    fn incidents_depuis(&mut self, debut: OffsetDateTime) -> Vec<Incident> {
        incidents_notes_depuis(debut)
    }

    fn garder_equilibre(&mut self, equilibre: &Equilibre) -> Result<(), String> {
        equilibre.enregistrer(&self.donnees)
    }

    fn ecrire_rapport(&mut self, passage: &Passage) {
        let d = passage.debut;
        let nom = format!(
            "reglage-gpu_{:04}-{:02}-{:02}_{:02}{:02}{:02}.txt",
            d.year(),
            u8::from(d.month()),
            d.day(),
            d.hour(),
            d.minute(),
            d.second()
        );
        let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
        let texte = format!("\u{feff}{}", passage.texte(&ordinateur));
        match fichiers::reecrire(&self.donnees.join("Rapports"), &nom, texte.as_bytes()) {
            Ok(chemin) => {
                self.consigner(&format!("{} ; rapport : Rapports\\{nom}", passage.bilan()));
                partage().rapport = Some(chemin);
            }
            Err(e) => self.consigner(&format!("rapport non écrit : {e}")),
        }
    }

    fn ouvrir_le_rapport(&mut self) {
        let rapport = partage().rapport.clone();
        if let Some(chemin) = rapport {
            crate::mon_pc::montrer(&chemin);
        }
    }

    fn marquer(&mut self, avant: EtatGpu) -> Result<(), String> {
        interruption::marquer(
            &self.donnees,
            &self.carte.identite(),
            &avant,
            aria_pc::diagnostic::maintenant(),
        )
    }

    fn effacer_la_marque(&mut self) {
        interruption::effacer(&self.donnees);
    }

    fn garder_profil(&mut self, etat: EtatGpu, note: &str) -> Result<String, String> {
        let quand = aria_pc::diagnostic::maintenant();
        let nom = format!(
            "{} du {:02}/{:02} {:02}:{:02}",
            note.split(" · ")
                .next()
                .unwrap_or_default()
                .trim_start_matches("Assistant "),
            quand.day(),
            u8::from(quand.month()),
            quand.hour(),
            quand.minute()
        );
        self.reglages()
            .enregistrer_profil(quand, &nom, &etat, note)
            .map(|()| nom)
    }
}

/// Rend la main à l'assistant quand le fil finit, quoi qu'il arrive.
struct Fin;

impl Drop for Fin {
    fn drop(&mut self) {
        bandeau::cacher();
        let mut p = partage();
        p.en_cours = false;
        p.ecran = None;
        p.progres = None;
        p.reponse = None;
        p.direct = None;
    }
}

/// Ce qu'un assistant interrompu permet de remettre sur cette carte.
fn proposition(reglages: &Reglages<'_>) -> Option<Interruption> {
    let limites = reglages.gpu.limites()?.prudentes();
    let actuel = reglages.lire().ok()?;
    interruption::a_proposer(reglages.donnees, &reglages.gpu.identite(), &limites, &actuel)
}

/// La proposition, telle que la page la montre.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterrompuVu {
    /// « 11/12 à 21:00 ».
    pub quand: Option<String>,
    pub avant: String,
}

/// Un assistant interrompu attend-il une réponse ? Lecture seule.
#[tauri::command(async)]
pub fn interruption_de_l_assistant(etat: State<'_, Etat>) -> Option<InterrompuVu> {
    if en_cours() {
        return None;
    }
    let carte = CarteReelle::ouvrir()?;
    let vu = proposition(&Reglages {
        gpu: &carte,
        donnees: etat.dossier.racine(),
    })?;
    Some(InterrompuVu {
        quand: vu.le.map(incidents::quand),
        avant: vu.avant.decrire(),
    })
}

/// La réponse à la proposition : remettre le réglage d'avant, ou laisser la carte comme elle est.
#[tauri::command(async)]
pub fn reprendre_apres_interruption(
    app: AppHandle,
    etat: State<'_, Etat>,
    remettre: bool,
) -> Result<(), String> {
    libre()?;
    let donnees = etat.dossier.racine();
    if !remettre {
        interruption::effacer(donnees);
        journal::consigner(
            &etat.dossier,
            "assistant",
            "interruption : la carte reste comme elle est",
        );
        return Ok(());
    }
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let carte = CarteConfiee::nouvelle(carte_utilisable()?, &app);
    let reglages = Reglages { gpu: &carte, donnees };
    let Some(vu) = proposition(&reglages) else {
        return Ok(());
    };
    let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
    let moment = Moment {
        quand: aria_pc::diagnostic::maintenant(),
        ordinateur: &ordinateur,
    };
    let issue = reglages.appliquer(moment, &vu.avant, true);
    let ligne = match &issue {
        Ok(()) => format!("interruption : réglage d'avant remis ({})", vu.avant.decrire()),
        Err(e) => format!("interruption : réglage d'avant non remis : {e}"),
    };
    journal::consigner(&etat.dossier, "assistant", &ligne);
    // La marque reste après un refus : la proposition reviendra.
    if issue.is_ok() {
        interruption::effacer(donnees);
    }
    issue
}

/// Le résultat d'Équilibre, tel que la page le montre.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EquilibreVu {
    /// Mesuré au banc d'essai : Économie et Performance sont possibles.
    pub debloque: bool,
    pub texte: String,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CarteVue {
    pub sans_plafond: bool,
    pub puissance_max_w: u32,
    pub puissance_usine_w: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueAssistant {
    pub en_cours: bool,
    /// Pourquoi l'assistant ne peut pas démarrer.
    pub indisponible: Option<String>,
    pub numero: u64,
    pub ecran: Option<Ecran>,
    pub faites: Option<u64>,
    pub prevues: Option<u64>,
    pub direct: Option<Direct>,
    pub equilibre: Option<EquilibreVu>,
    pub carte: CarteVue,
    pub sur_batterie: bool,
    /// Une carte NVIDIA répond : le banc d'essai peut se tester, même sans installer l'appli.
    pub banc_possible: bool,
}

/// La carte, si l'assistant peut s'en servir.
fn carte_utilisable() -> Result<CarteReelle, String> {
    let carte = CarteReelle::ouvrir()
        .ok_or("Aucune carte NVIDIA réglable : il faut une carte récente avec son pilote installé.")?;
    // Chaque palier s'écrit sur la carte par le processus élevé, qui ne travaille que depuis Program Files (socle,
    // décision 0018) : ailleurs, un programme sans droits pourrait remplacer l'exe et prendre les siens.
    if !cfg!(debug_assertions) {
        carte
            .tache_possible()
            .map_err(|_| "Installe Aria Cockpit pour utiliser l'assistant.".to_owned())?;
    }
    Ok(carte)
}

fn equilibre_vu(equilibre: &Equilibre, pilote: &str) -> Option<EquilibreVu> {
    let reglage = equilibre.reglage()?;
    let jour = equilibre.jour();
    if equilibre.bench_fps.is_none() {
        return Some(EquilibreVu {
            debloque: false,
            texte: format!(
                "L'Équilibre du {jour} a été mesuré en jeu : refais-le, au banc d'essai, pour débloquer Économie et \
                 Performance."
            ),
        });
    }
    let plafond_seul = if equilibre.found_offset {
        ""
    } else {
        " Aucun décalage stable trouvé : plafond seul."
    };
    let change = if !equilibre.driver_version.is_empty() && equilibre.driver_version != pilote {
        " Le pilote NVIDIA a changé depuis : refaire Équilibre est conseillé."
    } else {
        ""
    };
    Some(EquilibreVu {
        debloque: true,
        texte: format!(
            "Équilibre du {jour} : {}.{plafond_seul}{change}",
            reglage.decrire()
        ),
    })
}

/// L'écran courant, ou ce qu'il faut pour commencer. Lecture seule.
#[tauri::command(async)]
pub fn etat_de_l_assistant(etat: State<'_, Etat>) -> VueAssistant {
    let mut vue = {
        let p = partage();
        VueAssistant {
            en_cours: p.en_cours,
            indisponible: None,
            numero: p.numero,
            ecran: p.ecran.clone(),
            faites: p.progres.map(|(f, _)| f),
            prevues: p.progres.map(|(_, t)| t),
            direct: p.direct,
            equilibre: None,
            carte: CarteVue::default(),
            sur_batterie: false,
            banc_possible: false,
        }
    };
    if vue.en_cours {
        return vue;
    }
    vue.sur_batterie = aria_pc::inventaire::sur_batterie();
    vue.banc_possible = Carte::ouvrir().is_some();
    match carte_utilisable() {
        Ok(carte) => {
            if let Some(limites) = carte.limites() {
                vue.carte = CarteVue {
                    sans_plafond: !limites.plafond_possible,
                    puissance_max_w: limites.puissance_max_mw / 1000,
                    puissance_usine_w: limites.puissance_usine_mw / 1000,
                };
            }
            let identite = carte.identite();
            vue.equilibre = Equilibre::charger(etat.dossier.racine(), &identite)
                .and_then(|e| equilibre_vu(&e, &identite.pilote));
        }
        Err(raison) => vue.indisponible = Some(raison),
    }
    vue
}

fn preparer(app: &AppHandle, dossier: Dossier) -> Result<(Contexte, PosteReel), String> {
    let carte = CarteConfiee::nouvelle(carte_utilisable()?, app);
    let releve = Carte::ouvrir().ok_or("La carte graphique ne répond pas.")?;
    let donnees = dossier.racine().to_path_buf();
    let reglages = Reglages {
        gpu: &carte,
        donnees: &donnees,
    };
    let limites = carte
        .limites()
        .ok_or("Les plages de la carte ne se lisent pas.")?
        .prudentes();
    // Sans réponse à la proposition, un nouveau départ prendrait le palier resté sur la carte pour le réglage d'avant.
    if proposition(&reglages).is_some() {
        return Err(
            "Un assistant a été interrompu : réponds d'abord à sa proposition, en haut de la page."
                .to_owned(),
        );
    }
    let identite = carte.identite();
    let contexte = Contexte {
        limites,
        avant: reglages.lire()?,
        reglage_d_aria: reglages.origine().is_some(),
        equilibre: Equilibre::charger(&donnees, &identite),
        definition: definition_de_l_ecran(app),
        demarrage_possible: carte.tache_possible().is_ok(),
        identite,
    };
    let poste = PosteReel {
        app: app.clone(),
        banc: banc()?,
        journal: dossier,
        donnees,
        carte,
        releve,
    };
    Ok((contexte, poste))
}

/// Lance l'assistant ; la page suit ensuite ses écrans.
#[tauri::command(async)]
pub fn commencer_l_assistant(app: AppHandle, etat: State<'_, Etat>, objectif: String) -> Result<(), String> {
    let objectif = match objectif.as_str() {
        "equilibre" => Objectif::Equilibre,
        "economie" => Objectif::Economie,
        "performance" => Objectif::Performance,
        _ => return Err("Mode inconnu.".to_owned()),
    };
    {
        let mut p = partage();
        if p.en_cours {
            return Err("L'assistant travaille déjà.".to_owned());
        }
        if p.essai {
            return Err(ESSAI_EN_COURS.to_owned());
        }
        p.en_cours = true;
        p.ecran = None;
        p.rapport = None;
    }
    let fin = Fin;
    ABANDON.store(false, Ordering::SeqCst);
    let dossier = etat.dossier.clone();
    let (pret, preparation) = mpsc::channel();
    // La carte s'ouvre dans le fil qui s'en servira ; la commande attend de savoir s'il peut commencer.
    std::thread::spawn(move || {
        let _fin = fin;
        let (contexte, mut poste) = match preparer(&app, dossier) {
            Ok(prets) => prets,
            Err(e) => {
                let _ = pret.send(Err(e));
                return;
            }
        };
        let _ = pret.send(Ok(()));
        poste.consigner(&format!("démarrage : {}", nom_du_mode(objectif)));
        let tache = taches::commencer(&app, "Assistant GPU");
        // L'assistant prend tout l'écran : le PC n'a que lui à faire, et les résultats se lisent d'un coup d'œil.
        let fenetre = app.get_webview_window("principale");
        if let Some(f) = &fenetre {
            let _ = f.set_fullscreen(true);
        }
        derouler(&mut poste, &contexte, objectif);
        if let Some(f) = &fenetre {
            let _ = f.set_fullscreen(false);
        }
        poste.consigner("terminé");
        tache.finir(Ok(String::new()));
    });
    preparation
        .recv()
        .unwrap_or_else(|_| Err("L'assistant n'a pas pu démarrer.".to_owned()))
}

/// La réponse à l'écran `numero`. « Tout annuler » vaut aussi pendant une mesure.
#[tauri::command(async)]
pub fn repondre_a_l_assistant(numero: u64, choix: Choix) -> Result<(), String> {
    let mut p = partage();
    if p.numero != numero || !p.ecran.as_ref().is_some_and(|e| e.propose(choix)) {
        return Err("Cet écran n'est plus d'actualité.".to_owned());
    }
    if choix == Choix::ToutAnnuler {
        ABANDON.store(true, Ordering::SeqCst);
        ARRET.store(true, Ordering::SeqCst);
    }
    if let Some(envoyer) = p.reponse.take() {
        // Le fil attend : s'il est parti, il n'y a plus rien à faire.
        let _ = envoyer.send(choix);
    }
    Ok(())
}

/// Arrête la mesure en cours : ce qui a été relevé reste, le palier n'est pas jugé.
#[tauri::command(async)]
pub fn arreter_la_mesure() {
    ARRET.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use aria_reglages::assistant::banc::{Controle, Passe as PasseDuBanc};

    use super::*;

    #[test]
    fn le_banc_ne_sert_qu_a_un_test_a_la_fois() {
        let essai = garder_pour_un_essai().unwrap();
        assert!(garder_pour_un_essai().is_err());
        assert!(libre().unwrap_err().contains("banc d'essai"));
        assert!(occupation().is_some());
        drop(essai);
        assert!(libre().is_ok() && occupation().is_none());
    }

    #[test]
    fn le_journal_dit_ce_que_le_banc_a_vu() {
        let rapport = Rapport {
            statut: "terminé".to_owned(),
            resultats: vec![PasseDuBanc {
                fps_moyen: 136.9,
                arriere_plan_s: 42.0,
                plafond: Some("G-SYNC".to_owned()),
                ..PasseDuBanc::default()
            }],
            remarques: vec![
                "Autre remarque.".to_owned(),
                "Premier plan : pris par le banc.".to_owned(),
            ],
            ..Rapport::default()
        };
        let rendu = Passe::Rendu {
            definition: 1440,
            secondes: 180,
        };
        assert_eq!(
            resume_de_la_passe(&rendu, &rapport),
            "banc --qualite ultra --def 1440 --duree 185 : terminé, 136.9 FPS, 42 s en arrière-plan, images plafonnées \
             ; Premier plan : pris par le banc."
        );
        let controle = Passe::Controle {
            controle: Controle::Calcul,
            secondes: 60,
            precedent: None,
        };
        assert_eq!(
            resume_de_la_passe(&controle, &Rapport::manquant("Pilote perdu.")),
            "banc --calcul --duree 60 : erreur (Pilote perdu.)"
        );
    }
}
