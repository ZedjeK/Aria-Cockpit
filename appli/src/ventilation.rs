//! La ventilation côté appli : la courbe tourne dans un processus à part (`--ventilation`), lancé avec les droits de
//! l'appli. Il tient les ventilateurs une seconde après l'autre et les rend au pilote NVIDIA dès que son entrée se
//! ferme : quand la personne rend la main, quand l'appli se ferme, et même quand elle plante. La page ne décide de
//! rien : elle demande, et lit ce que la courbe fait.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use aria_coeur::donnees::Dossier;
use aria_coeur::fenetre::Etat;
use aria_coeur::journal;
use aria_reglages::ventilation::boucle::Ventilateurs;
use aria_reglages::ventilation::boucle::{DEMANDE_MAX, Demande, Message, PAS, Releve, servir};
use aria_reglages::ventilation::courbe::{Controleur, Point, TOUTES_FAITES, verifier};
use aria_reglages::ventilation::fichiers_de_courbes::{self, Choix, nom_valide};
use aria_reglages::windows_gpu::exe_installe;
use aria_reglages::windows_ventilateurs::{Capacites, VraisVentilateurs};
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, RunEvent, State, Wry};

/// L'argument par lequel l'appli relance son exe pour tenir la courbe.
pub const ARGUMENT: &str = "--ventilation";
/// Le temps que le processus de la courbe a pour dire qu'il est prêt, ou pour rendre les ventilateurs.
const ATTENTE: Duration = Duration::from_secs(8);
const LIGNE_MAX: u64 = 4096;

/// Un point d'une courbe, tel que la page le lit et l'écrit.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointVu {
    pub temperature: u32,
    pub vitesse: u32,
}

impl From<Point> for PointVu {
    fn from(p: Point) -> Self {
        Self {
            temperature: p.temperature,
            vitesse: p.vitesse,
        }
    }
}

impl From<PointVu> for Point {
    fn from(p: PointVu) -> Self {
        Self {
            temperature: p.temperature,
            vitesse: p.vitesse,
        }
    }
}

fn points_de(vus: Vec<PointVu>) -> Vec<Point> {
    vus.into_iter().map(Point::from).collect()
}

/// Une courbe, toute faite ou enregistrée.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CourbeVue {
    pub nom: String,
    pub points: Vec<PointVu>,
    pub faite: bool,
}

/// La courbe qui tient les ventilateurs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnPlace {
    pub nom: String,
    pub points: Vec<PointVu>,
    /// Elle repart à chaque lancement de l'appli.
    pub garder: bool,
}

/// Ce qui change d'une seconde à l'autre, lu sans toucher la carte.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Direct {
    pub en_place: Option<EnPlace>,
    pub releve: Option<Releve>,
    /// Pourquoi la courbe s'est arrêtée sans qu'on le lui demande.
    pub echec: Option<String>,
}

/// Tout ce que la page montre.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueVentilation {
    pub indisponible: Option<String>,
    pub ventilateurs: u32,
    pub min: u32,
    pub max: u32,
    pub direct: Direct,
    /// La dernière courbe choisie, tenue ou non : la page la reprend dans « Ma courbe ».
    pub derniere: Option<EnPlace>,
    pub toutes_faites: Vec<CourbeVue>,
    pub mes_courbes: Vec<CourbeVue>,
    /// Un autre outil (ou un arrêt brutal) a laissé les ventilateurs en manuel.
    pub autre_outil: bool,
    /// Ce que l'appli a fait au lancement : ventilateurs rendus, courbe relancée.
    pub note: Option<String>,
}

struct Tenue {
    enfant: Child,
    entree: ChildStdin,
}

#[derive(Default)]
struct Partage {
    tenue: Option<Tenue>,
    en_place: Option<EnPlace>,
    releve: Option<Releve>,
    echec: Option<String>,
    note: Option<String>,
    /// Change à chaque départ et à chaque arrêt voulu : les messages d'une courbe dépassée ne comptent plus.
    generation: u64,
}

static PARTAGE: Mutex<Option<Partage>> = Mutex::new(None);
/// Un départ ou un arrêt à la fois.
static OPERATION: Mutex<()> = Mutex::new(());
static CAPACITES: OnceLock<Capacites> = OnceLock::new();
/// L'appli, pour redessiner l'icône de notification depuis les fils de la courbe.
static APPLI: OnceLock<AppHandle<Wry>> = OnceLock::new();

fn partage() -> MutexGuard<'static, Option<Partage>> {
    PARTAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn avec<R>(f: impl FnOnce(&mut Partage) -> R) -> R {
    f(partage().get_or_insert_with(Partage::default))
}

fn une_operation() -> MutexGuard<'static, ()> {
    OPERATION.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Le nom de la courbe que l'appli tient, s'il y en a une.
pub fn courbe_en_place() -> Option<String> {
    avec(|p| p.en_place.as_ref().map(|c| c.nom.clone()))
}

/// La courbe tourne-t-elle ?
pub fn en_cours() -> bool {
    avec(|p| p.tenue.is_some())
}

/// L'icône de notification dit ce que fait la courbe : pleine tant qu'elle tient les ventilateurs, orange quand elle
/// s'est arrêtée sans qu'on le lui demande.
fn montrer_dans_l_icone() {
    let Some(app) = APPLI.get() else {
        return;
    };
    let (actif, attention) = avec(|p| {
        (
            p.en_place
                .as_ref()
                .map(|c| format!("courbe de ventilation « {} »", c.nom)),
            p.echec
                .as_ref()
                .map(|_| "courbe de ventilation arrêtée".to_owned()),
        )
    });
    aria_coeur::fenetre::icone::changer(app, |etat| {
        etat.actif = actif;
        etat.attention = attention;
    });
}

fn consigner(dossier: &Dossier, texte: &str) {
    journal::consigner(dossier, "ventilateur", texte);
}

/// Les ventilateurs que l'appli sait piloter, notés une fois lus.
fn capacites() -> Result<Capacites, String> {
    if let Some(c) = CAPACITES.get() {
        return Ok(*c);
    }
    let vrais = VraisVentilateurs::ouvrir()?;
    Ok(*CAPACITES.get_or_init(|| vrais.capacites))
}

/// L'exe qui tiendra la courbe : celui de l'appli installée, que seuls les administrateurs modifient. En
/// développement, l'appli n'a pas ses droits et n'a pas à être installée.
fn programme() -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        std::env::current_exe().map_err(|e| e.to_string())
    } else {
        exe_installe().map_err(|_| "Installe Aria Cockpit pour tenir une courbe de ventilation.".to_owned())
    }
}

// ─── Le processus de la courbe ───────────────────────────────────────────────────────────────────────────────────

fn dire(message: &Message) {
    if let Ok(ligne) = serde_json::to_string(message) {
        let mut sortie = std::io::stdout().lock();
        // L'appli est partie : son entrée se ferme aussi, la boucle s'arrête d'elle-même.
        let _ = writeln!(sortie, "{ligne}").and_then(|()| sortie.flush());
    }
}

/// `Aria-Cockpit.exe --ventilation` : tient la courbe reçue sur l'entrée jusqu'à la fermeture de celle-ci.
pub fn enfant() -> ExitCode {
    let mut ligne = String::new();
    // Le verrou ne se partage pas entre fils : la lecture de la suite reprend le sien plus bas.
    let lu = std::io::stdin()
        .lock()
        .take(DEMANDE_MAX as u64 + 1)
        .read_line(&mut ligne);
    let demande = match lu {
        Ok(0) | Err(_) => Err("Aucune courbe reçue.".to_owned()),
        Ok(_) => Demande::lire(ligne.trim_end()),
    };
    let ouverts = demande.and_then(|d| VraisVentilateurs::ouvrir().map(|v| (d, v)));
    let (demande, mut ventilateurs) = match ouverts {
        Ok(prets) => prets,
        Err(erreur) => {
            dire(&Message::Fin { erreur: Some(erreur) });
            return ExitCode::FAILURE;
        }
    };
    let Capacites {
        ventilateurs: nombre,
        min,
        max,
    } = ventilateurs.capacites;
    let mut controleur = match Controleur::nouveau(&demande.courbe, min, max) {
        Ok(c) => c,
        Err(erreur) => {
            dire(&Message::Fin { erreur: Some(erreur) });
            return ExitCode::FAILURE;
        }
    };
    // Plus rien à lire de l'appli : seule la fermeture de l'entrée compte.
    let (arreter, arret) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        for ligne in std::io::stdin().lock().lines() {
            if ligne.is_err() {
                break;
            }
        }
        drop(arreter);
    });
    // `servir` dit « prête » une fois les ventilateurs au pilote, et « fin » après les lui avoir rendus.
    let pret = Message::Pret {
        ventilateurs: nombre,
        min,
        max,
    };
    let erreur = servir(&mut controleur, &mut ventilateurs, &arret, PAS, &pret, &mut |m| {
        dire(m)
    });
    if erreur.is_some() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

// ─── L'appli face au processus ───────────────────────────────────────────────────────────────────────────────────

/// Rend les ventilateurs au pilote depuis l'appli elle-même : le processus de la courbe n'a pas pu le faire.
fn rendre_soi_meme() -> Result<(), String> {
    VraisVentilateurs::ouvrir()?.rendre()
}

fn lire_la_sortie(
    enfant_sortie: std::process::ChildStdout,
    generation: u64,
    premier: mpsc::Sender<Message>,
    donnees: PathBuf,
    dossier: Dossier,
) {
    let mut lecteur = BufReader::new(enfant_sortie);
    let mut annonce = Some(premier);
    let mut fini = false;
    loop {
        let mut ligne = Vec::new();
        match (&mut lecteur).take(LIGNE_MAX).read_until(b'\n', &mut ligne) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(message) = serde_json::from_slice::<Message>(&ligne) else {
            continue;
        };
        if let Some(envoyer) = annonce.take() {
            // Le premier message répond à la demande de départ.
            let _ = envoyer.send(message.clone());
            if matches!(message, Message::Fin { .. }) {
                fini = true;
                break;
            }
            continue;
        }
        match message {
            Message::Releve(releve) => avec(|p| {
                if p.generation == generation {
                    p.releve = Some(releve);
                }
            }),
            Message::Fin { erreur } => {
                fini = true;
                fin_inattendue(generation, erreur, &donnees, &dossier);
                break;
            }
            Message::Pret { .. } => {}
        }
    }
    if !fini {
        // Le processus a disparu sans rien dire : les ventilateurs peuvent être restés en manuel.
        let rendu = rendre_soi_meme();
        let texte = match rendu {
            Ok(()) => "Le processus de la courbe s'est arrêté ; les ventilateurs ont été rendus au pilote."
                .to_owned(),
            Err(e) => format!(
                "Le processus de la courbe s'est arrêté et les ventilateurs ne sont pas revenus au pilote. {e}"
            ),
        };
        fin_inattendue(generation, Some(texte), &donnees, &dossier);
    }
}

/// La courbe s'est arrêtée sans qu'on le lui demande : elle reste à relancer au prochain lancement.
fn fin_inattendue(generation: u64, erreur: Option<String>, donnees: &Path, dossier: &Dossier) {
    let courante = avec(|p| {
        if p.generation != generation {
            return false;
        }
        p.generation += 1;
        p.en_place = None;
        p.releve = None;
        p.echec = erreur
            .clone()
            .or_else(|| Some("La courbe s'est arrêtée.".to_owned()));
        // Le processus est fini ou va l'être : rien à tuer, mais à attendre pour ne pas laisser de zombie.
        if let Some(mut tenue) = p.tenue.take() {
            let _ = tenue.enfant.wait();
        }
        true
    });
    if !courante {
        return;
    }
    let _ = Choix::noter_l_arret(donnees, false);
    consigner(
        dossier,
        &format!(
            "courbe arrêtée : {}",
            erreur.as_deref().unwrap_or("sans raison donnée"),
        ),
    );
    montrer_dans_l_icone();
}

/// Attend la fin du processus, puis le tue s'il ne vient pas.
fn attendre(enfant: &mut Child) {
    let limite = Instant::now() + ATTENTE;
    while Instant::now() < limite {
        match enfant.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let _ = enfant.kill();
    let _ = enfant.wait();
    // Tué avant d'avoir rendu la main : on la rend nous-mêmes.
    let _ = rendre_soi_meme();
}

/// Arrête la courbe et rend les ventilateurs au pilote. Rien à faire si elle ne tourne pas.
fn arreter(donnees: &Path, par_la_personne: bool, dossier: &Dossier) {
    let tenue = avec(|p| {
        p.generation += 1;
        p.en_place = None;
        p.releve = None;
        p.tenue.take()
    });
    let Some(Tenue { mut enfant, entree }) = tenue else {
        return;
    };
    // Fermer l'entrée est la demande d'arrêt : le processus rend la main au pilote avant de partir.
    drop(entree);
    attendre(&mut enfant);
    let _ = Choix::noter_l_arret(donnees, par_la_personne);
    consigner(
        dossier,
        if par_la_personne {
            "courbe arrêtée : ventilateurs rendus au pilote"
        } else {
            "appli fermée : ventilateurs rendus au pilote"
        },
    );
    montrer_dans_l_icone();
}

/// Lance le processus, lui donne la courbe et attend qu'il dise qu'il la tient.
fn demarrer(
    nom: &str,
    points: &[Point],
    garder: bool,
    donnees: &Path,
    dossier: &Dossier,
) -> Result<(), String> {
    if !nom_valide(nom) {
        return Err("Donne un nom de 1 à 60 caractères.".to_owned());
    }
    verifier(points)?;
    let exe = programme()?;
    capacites()?;
    let _seule = une_operation();
    arreter(donnees, true, dossier);
    // Noté avant de démarrer : si l'appli s'arrête brutalement, le prochain lancement rendra la main au pilote.
    let choix = Choix {
        name: nom.trim().to_owned(),
        points: points.to_vec(),
        active: true,
        resume: garder,
    };
    choix.enregistrer(donnees)?;
    let issue = lancer(&exe, nom.trim(), points, garder, donnees, dossier);
    if let Err(e) = &issue {
        // Refusée d'emblée par la carte : inutile de la retenter à chaque lancement.
        let _ = Choix::noter_l_arret(donnees, true);
        // Sans le nom de la courbe : le journal n'écrit rien de ce que la personne a saisi (contrat).
        consigner(dossier, &format!("courbe refusée : {e}"));
    }
    issue
}

fn lancer(
    exe: &Path,
    nom: &str,
    points: &[Point],
    garder: bool,
    donnees: &Path,
    dossier: &Dossier,
) -> Result<(), String> {
    let mut enfant = Command::new(exe)
        .arg(ARGUMENT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Le processus de la courbe n'a pas pu démarrer : {e}"))?;
    let (Some(sortie), Some(mut entree)) = (enfant.stdout.take(), enfant.stdin.take()) else {
        let _ = enfant.kill();
        return Err("Les sorties du processus de la courbe sont indisponibles.".to_owned());
    };
    let demande = serde_json::to_string(&Demande {
        courbe: points.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    if writeln!(entree, "{demande}")
        .and_then(|()| entree.flush())
        .is_err()
    {
        let _ = enfant.kill();
        return Err("Le processus de la courbe ne répond pas.".to_owned());
    }
    let generation = avec(|p| {
        p.generation += 1;
        p.echec = None;
        p.generation
    });
    let (envoyer, recevoir) = mpsc::channel();
    let (d, j) = (donnees.to_path_buf(), dossier.clone());
    std::thread::spawn(move || lire_la_sortie(sortie, generation, envoyer, d, j));
    match recevoir.recv_timeout(ATTENTE) {
        Ok(Message::Pret { .. }) => {}
        Ok(Message::Fin { erreur }) => {
            let _ = enfant.wait();
            return Err(erreur.unwrap_or_else(|| "La courbe n'a pas démarré.".to_owned()));
        }
        Ok(Message::Releve(_)) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
            drop(entree);
            attendre(&mut enfant);
            return Err("Les ventilateurs ne répondent pas.".to_owned());
        }
    }
    let mut tenue = Some(Tenue { enfant, entree });
    let en_place = avec(|p| {
        // La courbe a pu s'arrêter entre-temps : son message de fin a déjà tout remis à zéro.
        if p.generation != generation {
            return false;
        }
        p.tenue = tenue.take();
        p.en_place = Some(EnPlace {
            nom: nom.to_owned(),
            points: points.iter().copied().map(PointVu::from).collect(),
            garder,
        });
        true
    });
    if !en_place {
        if let Some(mut finie) = tenue {
            let _ = finie.enfant.wait();
        }
        return Err(
            avec(|p| p.echec.clone()).unwrap_or_else(|| "La courbe s'est arrêtée aussitôt.".to_owned())
        );
    }
    montrer_dans_l_icone();
    montrer_dans_l_icone();
    consigner(
        dossier,
        &format!(
            "courbe en place{}",
            if garder { ", gardée au démarrage" } else { "" }
        ),
    );
    Ok(())
}

// ─── Au lancement et à la fermeture de l'appli ───────────────────────────────────────────────────────────────────

/// Après un arrêt brutal, les ventilateurs sont rendus au pilote ; puis la courbe gardée repart.
fn reprendre(donnees: &Path, dossier: &Dossier) {
    let Some(choix) = Choix::charger(donnees) else {
        return;
    };
    if choix.active {
        let note = match rendre_soi_meme() {
            Ok(()) => "Aria Cockpit s'était arrêté pendant qu'il pilotait les ventilateurs : ils ont été rendus au pilote NVIDIA.".to_owned(),
            Err(e) => format!(
                "Aria Cockpit s'était arrêté pendant qu'il pilotait les ventilateurs, et le pilote n'a pas repris la main. {e}"
            ),
        };
        let _ = Choix::noter_l_arret(donnees, false);
        consigner(dossier, &note);
        avec(|p| p.note = Some(note));
    }
    if choix.resume {
        match demarrer(&choix.name, &choix.points, true, donnees, dossier) {
            Ok(()) => avec(|p| {
                let relance = format!("Courbe de ventilation « {} » relancée.", choix.name);
                p.note = Some(
                    p.note
                        .take()
                        .map_or(relance.clone(), |avant| format!("{avant} {relance}")),
                );
            }),
            Err(e) => avec(|p| p.echec = Some(format!("Courbe « {} » non relancée : {e}", choix.name))),
        }
    }
}

/// Le greffon qui suit la vie de l'appli : la courbe gardée repart à l'ouverture, les ventilateurs sont rendus au pilote
/// à la fermeture.
pub fn greffon() -> TauriPlugin<Wry> {
    Builder::new("ventilation")
        .setup(|app, _| {
            let _ = APPLI.set(app.clone());
            Ok(())
        })
        .on_event(|app: &AppHandle<Wry>, evenement: &RunEvent| match evenement {
            RunEvent::Ready => {
                let dossier = app.state::<Etat>().dossier.clone();
                let donnees = dossier.racine().to_path_buf();
                // La carte et le processus se font attendre : pas sur le fil de la fenêtre.
                std::thread::spawn(move || reprendre(&donnees, &dossier));
            }
            RunEvent::Exit => {
                let dossier = app.state::<Etat>().dossier.clone();
                let donnees = dossier.racine().to_path_buf();
                let _seule = une_operation();
                arreter(&donnees, false, &dossier);
            }
            _ => {}
        })
        .build()
}

// ─── Les commandes ───────────────────────────────────────────────────────────────────────────────────────────────

fn vue_de(nom: String, points: Vec<Point>, faite: bool) -> CourbeVue {
    CourbeVue {
        nom,
        points: points.into_iter().map(PointVu::from).collect(),
        faite,
    }
}

fn direct() -> Direct {
    avec(|p| Direct {
        en_place: p.en_place.clone(),
        releve: p.releve,
        echec: p.echec.clone(),
    })
}

/// Ce que la courbe fait à l'instant. Lecture seule, sans toucher la carte : la page la relit chaque seconde.
#[tauri::command]
pub fn direct_de_la_ventilation() -> Direct {
    direct()
}

/// Les ventilateurs, les courbes et ce que la courbe fait. Lecture seule.
#[tauri::command(async)]
pub fn etat_de_la_ventilation(etat: State<'_, Etat>) -> VueVentilation {
    let donnees = etat.dossier.racine();
    let toutes_faites = TOUTES_FAITES
        .iter()
        .map(|(nom, points)| vue_de((*nom).to_owned(), points.to_vec(), true))
        .collect();
    let mes_courbes = fichiers_de_courbes::profils(donnees)
        .into_iter()
        .map(|p| vue_de(p.name, p.points, false))
        .collect();
    let derniere = Choix::charger(donnees).map(|c| EnPlace {
        nom: c.name,
        points: c.points.into_iter().map(PointVu::from).collect(),
        garder: c.resume,
    });
    let (indisponible, ventilateurs, min, max, autre_outil) = match VraisVentilateurs::ouvrir() {
        Ok(vrais) => {
            let c = vrais.capacites;
            // Une courbe qui tourne les tient elle-même en manuel : seul un autre outil se signale.
            let autre = !en_cours() && vrais.en_manuel();
            (None, c.ventilateurs, c.min, c.max, autre)
        }
        Err(raison) => (Some(raison), 0, 0, 100, false),
    };
    VueVentilation {
        indisponible,
        ventilateurs,
        min,
        max,
        direct: direct(),
        derniere,
        toutes_faites,
        mes_courbes,
        autre_outil,
        note: avec(|p| p.note.take()),
    }
}

/// Tient cette courbe, après l'accord donné dans la page. Remplace celle qui tourne.
#[tauri::command(async)]
pub fn appliquer_la_courbe(
    etat: State<'_, Etat>,
    nom: String,
    points: Vec<PointVu>,
    garder: bool,
) -> Result<(), String> {
    demarrer(
        &nom,
        &points_de(points),
        garder,
        etat.dossier.racine(),
        &etat.dossier,
    )
}

/// Rend les ventilateurs au pilote NVIDIA ; la courbe ne repartira pas d'elle-même.
#[tauri::command(async)]
pub fn rendre_la_main_au_pilote(etat: State<'_, Etat>) -> Result<(), String> {
    let _seule = une_operation();
    let tournait = en_cours();
    arreter(etat.dossier.racine(), true, &etat.dossier);
    // Même sans courbe en route, des ventilateurs laissés en manuel par un arrêt brutal ou un autre outil se rendent.
    if !tournait {
        rendre_soi_meme()?;
        consigner(&etat.dossier, "ventilateurs rendus au pilote");
    }
    avec(|p| p.echec = None);
    Ok(())
}

/// Garde une courbe sous un nom, en remplaçant celle de même nom.
#[tauri::command(async)]
pub fn enregistrer_une_courbe(
    etat: State<'_, Etat>,
    nom: String,
    points: Vec<PointVu>,
) -> Result<(), String> {
    let le = aria_pc::diagnostic::maintenant()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    fichiers_de_courbes::enregistrer_profil(etat.dossier.racine(), &nom, &points_de(points), le)?;
    consigner(&etat.dossier, &format!("courbe « {} » enregistrée", nom.trim()));
    Ok(())
}

#[tauri::command(async)]
pub fn supprimer_une_courbe(etat: State<'_, Etat>, nom: String) -> Result<(), String> {
    fichiers_de_courbes::supprimer_profil(etat.dossier.racine(), &nom)?;
    consigner(&etat.dossier, &format!("courbe « {} » supprimée", nom.trim()));
    Ok(())
}
