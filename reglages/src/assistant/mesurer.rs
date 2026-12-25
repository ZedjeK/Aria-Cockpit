//! Les mesures : le banc d'essai tourne dans son propre processus, qui garde sa fenêtre d'une passe à l'autre, pendant
//! qu'on relève la carte chaque seconde. Lecture seule : rien n'est réglé ici.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use aria_pc::incidents::{Genre, Incident};
use time::OffsetDateTime;

use super::banc::Rapport;
use super::mesure::{Echantillon, Statistiques};

/// Démarrage de la passe (shaders, image de référence) et chauffe, avant les images mesurées.
pub const AVANCE_DU_BANC: Duration = Duration::from_secs(6);
/// De plus que la durée relevée, pour que le banc couvre toute la mesure.
pub const MARGE_DU_BANC: Duration = Duration::from_secs(5);
/// Au-delà de la durée prévue, le banc est jugé bloqué.
const DELAI_DE_GRACE: Duration = Duration::from_secs(120);
const PAS: Duration = Duration::from_millis(100);
/// Un rapport du banc fait quelques kilo-octets, sur une ligne : au-delà, ce n'en est plus un.
const LIGNE_MAX: u64 = 8 * 1024 * 1024;

/// Windows a-t-il noté un plantage pendant la mesure ? Une simple erreur du pilote ne compte que si elle tombe avant le
/// dernier relevé : le banc d'essai en provoque une en refermant ses ressources, sans que le réglage y soit pour rien.
/// Un pilote relancé ou un calcul fautif compte toujours.
#[must_use]
pub fn plantage(incidents: &[Incident], dernier_releve: OffsetDateTime) -> bool {
    incidents
        .iter()
        .any(|i| i.le <= dernier_releve || i.genre > Genre::ErreurDuPilote)
}

/// Le temps que le banc se montre et prenne le premier plan de lui-même ; ensuite, l'appli le lui donne.
const PRISE_PAR_LE_BANC: Duration = Duration::from_millis(600);
/// Le temps, depuis la demande, que l'un des deux y arrive avant de demander un clic.
const PRISE_DU_PREMIER_PLAN: Duration = Duration::from_millis(1500);
/// Ensuite, l'attente d'un clic de la personne ; sans clic, la mesure part et dira qu'elle était en arrière-plan.
const ATTENTE_DU_CLIC: Duration = Duration::from_secs(30);

/// Le début de la remarque qui dit comment le banc a eu le premier plan.
pub const PREMIER_PLAN: &str = "Premier plan : ";

/// Ce que l'appli peut dire à la personne pendant qu'une passe se prépare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Annonce {
    /// Windows a refusé le premier plan au banc : un clic sur sa fenêtre le lui donne.
    CliqueSurLeBanc,
    /// La passe part, sa durée court.
    Depart,
}

/// Ce qu'on demande au banc et combien de temps on relève.
pub struct Mesure<'a> {
    /// Les options de la passe, sans `--banc`.
    pub options: &'a [String],
    /// La fenêtre du banc doit être à l'écran : pour un rendu. Un contrôle calcule aussi bien sans elle.
    pub fenetre: bool,
    /// Attente avant le premier relevé.
    pub avance: Duration,
    /// Durée relevée.
    pub duree: Duration,
    /// Reçoit ce qu'il faut dire à la personne avant la passe.
    pub annoncer: &'a dyn Fn(Annonce),
}

/// Ce qu'une passe a donné.
pub struct Mesuree {
    pub rapport: Rapport,
    pub statistiques: Statistiques,
    /// Quand le dernier relevé a été pris, compté depuis la demande.
    pub dernier_releve: Duration,
}

struct Session {
    enfant: Child,
    entree: ChildStdin,
    lignes: Receiver<String>,
}

impl Session {
    fn envoyer(&mut self, commande: &serde_json::Value) -> std::io::Result<()> {
        writeln!(self.entree, "{commande}")?;
        self.entree.flush()
    }

    fn tuer(mut self) {
        // Déjà fini ou refusant de mourir : rien de plus à faire.
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

/// Le banc d'essai ouvert : lancé à la première passe, refermé avec lui.
pub struct Banc {
    programme: PathBuf,
    arguments: Vec<String>,
    session: Option<Session>,
    cache: bool,
    /// Ce processus tient-il le premier plan ?
    est_devant: fn(u32) -> bool,
    /// Laisse ce processus passer devant ; faux si Windows ne nous laisse pas céder ce droit.
    ceder: fn(u32) -> bool,
    /// Met la fenêtre de ce processus au premier plan, si l'appli l'occupe.
    donner: fn(u32),
    prise: Duration,
    attente: Duration,
}

impl Banc {
    /// `arguments` lance le banc en attente de ses passes (`--banc --serveur`).
    #[must_use]
    pub fn nouveau(programme: PathBuf, arguments: Vec<String>) -> Self {
        Self {
            programme,
            arguments,
            session: None,
            cache: false,
            est_devant,
            ceder: laisser_au_premier_plan,
            donner: donner_le_premier_plan,
            prise: PRISE_DU_PREMIER_PLAN,
            attente: ATTENTE_DU_CLIC,
        }
    }

    fn lancer(&self) -> std::io::Result<Session> {
        let mut enfant = Command::new(&self.programme)
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(sortie), Some(entree)) = (enfant.stdout.take(), enfant.stdin.take()) else {
            let _ = enfant.kill();
            return Err(std::io::Error::other("sorties du banc indisponibles"));
        };
        let (envoyer, lignes) = mpsc::channel();
        // La sortie se lit à côté : un tuyau plein bloquerait le banc.
        std::thread::spawn(move || {
            let mut lecteur = BufReader::new(sortie);
            loop {
                let mut ligne = Vec::new();
                match (&mut lecteur).take(LIGNE_MAX).read_until(b'\n', &mut ligne) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if envoyer
                            .send(String::from_utf8_lossy(&ligne).into_owned())
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Session {
            enfant,
            entree,
            lignes,
        })
    }

    /// Retire la fenêtre du banc pour laisser voir `devant` (l'identifiant du processus qui doit passer devant).
    pub fn cacher(&mut self, devant: u32) {
        if let Some(session) = &mut self.session {
            // Un banc qui ne répond plus se verra à la passe suivante.
            let _ = session.envoyer(&serde_json::json!({ "cacher": devant }));
            self.cache = true;
        }
    }

    fn arreter(&mut self) {
        if let Some(session) = self.session.take() {
            session.tuer();
        }
        self.cache = false;
    }

    /// Demande une passe, relève la carte et attend son rapport. `arret` l'interrompt ; `progres` reçoit les secondes
    /// relevées.
    pub fn mesurer(
        &mut self,
        mesure: &Mesure<'_>,
        relever: &mut dyn FnMut() -> Echantillon,
        arret: &AtomicBool,
        progres: &mut dyn FnMut(u64),
    ) -> Mesuree {
        let premier_plan = match self.demander(mesure, arret) {
            Ok(premier_plan) => premier_plan,
            Err(e) => {
                self.arreter();
                return Mesuree {
                    rapport: Rapport::manquant(&format!("Le banc d'essai n'a pas pu démarrer : {e}")),
                    statistiques: Statistiques::default(),
                    dernier_releve: Duration::ZERO,
                };
            }
        };
        let depart = Instant::now();
        let limite = mesure.avance + mesure.duree + DELAI_DE_GRACE;
        let fin_des_releves = mesure.avance + mesure.duree;
        let mut prochain = mesure.avance;
        let mut echantillons = Vec::new();
        let mut dernier_releve = Duration::ZERO;
        let mut rapport = loop {
            if arret.load(Ordering::Relaxed) {
                self.arreter();
                break Rapport {
                    statut: "interrompu".to_owned(),
                    ..Rapport::default()
                };
            }
            let recu = self.session.as_ref().map(|s| s.lignes.recv_timeout(PAS));
            match recu {
                Some(Ok(ligne)) if ligne.trim_start().starts_with('{') => break Rapport::lire(&ligne),
                Some(Ok(_) | Err(RecvTimeoutError::Timeout)) => {}
                // Le banc est mort sans écrire son rapport : le pilote, probablement.
                Some(Err(RecvTimeoutError::Disconnected)) | None => {
                    self.arreter();
                    break Rapport::lire("");
                }
            }
            let ecoule = depart.elapsed();
            if ecoule >= limite {
                self.arreter();
                break Rapport::manquant("Le banc d'essai ne s'est pas terminé à temps : arrêté.");
            }
            if ecoule >= prochain && ecoule < fin_des_releves {
                echantillons.push(relever());
                dernier_releve = ecoule;
                prochain += Duration::from_secs(1);
                progres(echantillons.len() as u64);
            }
        };
        rapport.remarques.extend(premier_plan);
        Mesuree {
            rapport,
            statistiques: Statistiques::de(&echantillons),
            dernier_releve,
        }
    }

    /// Demande la passe ; rend, pour un rendu, comment le banc a eu le premier plan.
    fn demander(&mut self, mesure: &Mesure<'_>, arret: &AtomicBool) -> std::io::Result<Option<String>> {
        // Un banc mort depuis la passe précédente est relancé.
        let mort = self
            .session
            .as_mut()
            .is_some_and(|s| !matches!(s.enfant.try_wait(), Ok(None)));
        if mort {
            self.arreter();
        }
        let session = match &mut self.session {
            Some(session) => session,
            vide => {
                // Le banc démarre fenêtre retirée.
                self.cache = true;
                let neuve = {
                    let programme = self.programme.clone();
                    let arguments = self.arguments.clone();
                    Self::nouveau(programme, arguments).lancer()?
                };
                vide.insert(neuve)
            }
        };
        let cede = (self.ceder)(session.enfant.id());
        if mesure.fenetre && self.cache {
            session.envoyer(&serde_json::json!({ "montrer": true }))?;
            self.cache = false;
        } else if !mesure.fenetre && !self.cache {
            session.envoyer(&serde_json::json!({ "cacher": std::process::id() }))?;
            self.cache = true;
        }
        let mut premier_plan = None;
        if mesure.fenetre {
            let banc = session.enfant.id();
            let prete = Instant::now();
            let mut donne = false;
            let mut demande = false;
            let mut appli_devant = false;
            // Un rendu ne vaut qu'au premier plan : on l'attend avant de partir, on ne le reprend pas après.
            while !(self.est_devant)(banc)
                && !arret.load(Ordering::Relaxed)
                && matches!(session.enfant.try_wait(), Ok(None))
                && prete.elapsed() < self.prise + self.attente
            {
                if !donne && prete.elapsed() >= PRISE_PAR_LE_BANC.min(self.prise) {
                    appli_devant = (self.est_devant)(std::process::id());
                    (self.donner)(banc);
                    donne = true;
                }
                if !demande && prete.elapsed() >= self.prise {
                    (mesure.annoncer)(Annonce::CliqueSurLeBanc);
                    demande = true;
                }
                std::thread::sleep(PAS);
            }
            let devant = if appli_devant {
                "l'appli"
            } else {
                "une autre fenêtre"
            };
            let comment = match ((self.est_devant)(banc), donne, demande) {
                (true, _, true) => format!("pris après un clic, {devant} était devant."),
                (true, true, false) => "refusé au banc, donné par l'appli.".to_owned(),
                (true, false, false) => "pris par le banc.".to_owned(),
                (false, ..) => format!("jamais obtenu, {devant} était devant."),
            };
            // Une autre fenêtre devant, l'appli n'a rien à céder : ce serait dit pour rien.
            let droit = if cede || !appli_devant {
                ""
            } else {
                " Windows a refusé que l'appli cède sa place."
            };
            premier_plan = Some(format!("{PREMIER_PLAN}{comment}{droit}"));
        }
        (mesure.annoncer)(Annonce::Depart);
        session.envoyer(&serde_json::json!({ "passe": mesure.options }))?;
        Ok(premier_plan)
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let Some(Session {
            mut enfant, entree, ..
        }) = self.session.take()
        else {
            return;
        };
        // Son entrée fermée, le banc se retire de lui-même ; au-delà de quelques secondes, on le coupe.
        drop(entree);
        let depart = Instant::now();
        while matches!(enfant.try_wait(), Ok(None)) && depart.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(PAS);
        }
        let _ = enfant.kill();
        let _ = enfant.wait();
    }
}

/// La fenêtre au premier plan est-elle à ce processus ?
#[cfg(windows)]
fn est_devant(processus: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut devant = 0_u32;
    // SAFETY : une variable locale à remplir ; une fenêtre disparue entre-temps la laisse à zéro.
    #[allow(unsafe_code)]
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&raw mut devant))
    };
    devant == processus
}

#[cfg(not(windows))]
fn est_devant(_processus: u32) -> bool {
    true
}

/// Le banc peut prendre le premier plan : en arrière-plan, le pilote le bride et la mesure est faussée. Rend faux si
/// Windows ne nous laisse pas céder ce droit.
#[cfg(windows)]
fn laisser_au_premier_plan(banc: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    // SAFETY : un identifiant de processus, aucun pointeur.
    #[allow(unsafe_code)]
    unsafe { AllowSetForegroundWindow(banc) }.is_ok()
}

#[cfg(not(windows))]
fn laisser_au_premier_plan(_banc: u32) -> bool {
    true
}

/// Met la fenêtre du banc devant à sa place : Windows peut le refuser au banc alors que l'appli occupe le premier plan
/// (vu sous Windows 11 26H2). Si la personne est sur une autre fenêtre, on ne la lui prend pas.
#[cfg(windows)]
fn donner_le_premier_plan(banc: u32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, SetForegroundWindow,
    };
    use windows::core::{PCWSTR, w};
    if !est_devant(std::process::id()) {
        return;
    }
    let mut precedente = None;
    // SAFETY : nom de classe constant ; la recherche s'arrête quand il n'y a plus de fenêtre de cette classe.
    #[allow(unsafe_code)]
    while let Ok(fenetre) = unsafe { FindWindowExW(None, precedente, w!("AriaBanc"), PCWSTR::null()) } {
        let mut processus = 0_u32;
        // SAFETY : une variable locale à remplir ; une fenêtre disparue entre-temps la laisse à zéro.
        #[allow(unsafe_code)]
        unsafe {
            GetWindowThreadProcessId(fenetre, Some(&raw mut processus))
        };
        if processus == banc {
            // SAFETY : une fenêtre trouvée à l'instant ; Windows peut refuser, et on demandera un clic.
            #[allow(unsafe_code)]
            let _ = unsafe { SetForegroundWindow(fenetre) };
            return;
        }
        precedente = Some(fenetre);
    }
}

#[cfg(not(windows))]
fn donner_le_premier_plan(_banc: u32) {}

#[cfg(all(test, windows))]
mod tests {
    use std::path::Path;

    use time::macros::datetime;

    use super::*;

    /// Un faux banc : note chaque ligne reçue, et à chaque passe attend puis écrit le rapport donné.
    fn faux_banc(dossier: &Path, secondes: u32, rapport: &str) -> std::io::Result<Banc> {
        std::fs::write(dossier.join("rapport.json"), format!("{rapport}\n"))?;
        let script = dossier.join("banc.ps1");
        let texte = [
            "$sortie = [Console]::OpenStandardOutput()",
            "while ($null -ne ($ligne = [Console]::In.ReadLine())) {",
            "    Add-Content -LiteralPath (Join-Path $PSScriptRoot 'recu.txt') -Value $ligne",
            "    if ($ligne -notlike '{\"passe\"*') { continue }",
            &format!("    Start-Sleep -Seconds {secondes}"),
            "    $octets = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'rapport.json'))",
            "    $sortie.Write($octets, 0, $octets.Length); $sortie.Flush()",
            "}",
        ]
        .join("\r\n");
        std::fs::write(&script, texte)?;
        let arguments = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"];
        let mut arguments: Vec<String> = arguments.map(str::to_owned).to_vec();
        arguments.push(script.to_string_lossy().into_owned());
        let mut banc = Banc::nouveau(PathBuf::from("powershell.exe"), arguments);
        // Il n'a pas de fenêtre : on le dit devant.
        banc.est_devant = |_| true;
        banc.ceder = |_| true;
        banc.donner = |_| {};
        Ok(banc)
    }

    fn passe(banc: &mut Banc, arret: bool) -> Mesuree {
        passe_avec(banc, arret, true)
    }

    fn passe_avec(banc: &mut Banc, arret: bool, fenetre: bool) -> Mesuree {
        let mesure = Mesure {
            options: &[],
            fenetre,
            avance: Duration::ZERO,
            duree: Duration::from_secs(30),
            annoncer: &|_| {},
        };
        let mut relever = || Echantillon {
            charge: Some(99),
            frequence: Some(2700),
            ..Echantillon::default()
        };
        banc.mesurer(&mesure, &mut relever, &AtomicBool::new(arret), &mut |_| {})
    }

    #[test]
    fn le_meme_banc_enchaine_les_passes_et_la_carte_est_relevee_pendant() {
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 2, "{\"statut\":\"terminé\"}").unwrap();
        let processus = |b: &Banc| b.session.as_ref().map(|s| s.enfant.id());
        let premiere = passe(&mut banc, false);
        let ouvert = processus(&banc);
        let seconde = passe(&mut banc, false);
        assert!(premiere.rapport.termine() && seconde.rapport.termine());
        assert!(ouvert.is_some());
        assert_eq!(processus(&banc), ouvert);
        assert!((2..=4).contains(&seconde.statistiques.secondes_actives));
        assert!(seconde.dernier_releve >= Duration::from_secs(1));
    }

    #[test]
    fn la_fenetre_n_est_demandee_que_pour_un_rendu() {
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 0, "{\"statut\":\"terminé\"}").unwrap();
        for fenetre in [false, true, true, false] {
            assert!(passe_avec(&mut banc, false, fenetre).rapport.termine());
        }
        let recu = std::fs::read_to_string(dossier.path().join("recu.txt")).unwrap();
        let ordres: Vec<&str> = recu
            .lines()
            .map(|l| {
                l.get(2..9)
                    .unwrap_or_default()
                    .split('"')
                    .next()
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(ordres, ["passe", "montrer", "passe", "passe", "cacher", "passe"]);
    }

    /// Joue une passe et rend ce qu'elle a annoncé, avec son rapport et sa durée.
    fn annonces(banc: &mut Banc, fenetre: bool, arret: bool) -> (Vec<Annonce>, Rapport, Duration) {
        let dites = std::cell::RefCell::new(Vec::new());
        let mesure = Mesure {
            options: &[],
            fenetre,
            avance: Duration::ZERO,
            duree: Duration::from_secs(30),
            annoncer: &|a| dites.borrow_mut().push(a),
        };
        let depart = Instant::now();
        let vue = banc.mesurer(
            &mesure,
            &mut Echantillon::default,
            &AtomicBool::new(arret),
            &mut |_| {},
        );
        (dites.into_inner(), vue.rapport, depart.elapsed())
    }

    #[test]
    fn un_rendu_refuse_au_premier_plan_demande_un_clic_puis_part_quand_meme() {
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 0, "{\"statut\":\"terminé\"}").unwrap();
        banc.est_devant = |_| false;
        banc.prise = Duration::from_millis(200);
        banc.attente = Duration::from_millis(600);
        let (dites, rapport, duree) = annonces(&mut banc, true, false);
        assert_eq!(dites, [Annonce::CliqueSurLeBanc, Annonce::Depart]);
        assert!(rapport.termine() && duree >= Duration::from_millis(800));
        assert_eq!(
            rapport.remarques,
            ["Premier plan : jamais obtenu, une autre fenêtre était devant."]
        );
        // Un contrôle calcule sans fenêtre : rien à demander.
        let (dites, rapport, _) = annonces(&mut banc, false, false);
        assert_eq!(dites, [Annonce::Depart]);
        assert!(rapport.remarques.is_empty());
        // Au premier plan de lui-même : rien à demander non plus.
        banc.est_devant = |_| true;
        let (dites, rapport, _) = annonces(&mut banc, true, false);
        assert_eq!(dites, [Annonce::Depart]);
        assert_eq!(rapport.remarques, ["Premier plan : pris par le banc."]);
    }

    #[test]
    fn refuse_au_banc_le_premier_plan_est_donne_par_l_appli_sans_clic() {
        static DONNE: AtomicBool = AtomicBool::new(false);
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 0, "{\"statut\":\"terminé\"}").unwrap();
        banc.est_devant = |processus| processus == std::process::id() || DONNE.load(Ordering::SeqCst);
        banc.donner = |_| DONNE.store(true, Ordering::SeqCst);
        let (dites, rapport, _) = annonces(&mut banc, true, false);
        assert_eq!(dites, [Annonce::Depart]);
        assert_eq!(
            rapport.remarques,
            ["Premier plan : refusé au banc, donné par l'appli."]
        );

        // Windows le refuse aux deux : le clic reste, et le rapport dit que l'appli était devant.
        banc.est_devant = |processus| processus == std::process::id();
        banc.ceder = |_| false;
        banc.attente = Duration::from_millis(300);
        let (dites, rapport, _) = annonces(&mut banc, true, false);
        assert_eq!(dites, [Annonce::CliqueSurLeBanc, Annonce::Depart]);
        assert_eq!(
            rapport.remarques,
            [
                "Premier plan : jamais obtenu, l'appli était devant. Windows a refusé que l'appli cède sa place."
            ]
        );
    }

    #[test]
    fn l_attente_du_clic_s_annule() {
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 0, "{\"statut\":\"terminé\"}").unwrap();
        banc.est_devant = |_| false;
        let (_, rapport, duree) = annonces(&mut banc, true, true);
        assert!(rapport.interrompu() && duree < Duration::from_secs(10));
    }

    #[test]
    fn un_arret_demande_coupe_le_banc_qui_repart_a_la_passe_suivante() {
        let dossier = tempfile::tempdir().unwrap();
        let mut banc = faux_banc(dossier.path(), 1, "{\"statut\":\"terminé\"}").unwrap();
        let depart = Instant::now();
        assert!(passe(&mut banc, true).rapport.interrompu());
        assert!(depart.elapsed() < Duration::from_secs(10) && banc.session.is_none());
        assert!(passe(&mut banc, false).rapport.termine());
    }

    #[test]
    fn un_banc_absent_est_dit() {
        let mut banc = Banc::nouveau(PathBuf::from("C:\\introuvable\\banc.exe"), Vec::new());
        let rapport = passe(&mut banc, false).rapport;
        assert!(rapport.erreurs.iter().any(|e| e.contains("n'a pas pu démarrer")));
    }

    #[test]
    fn l_erreur_du_pilote_a_la_fermeture_du_banc_n_est_pas_un_plantage() {
        let dernier = datetime!(2026-12-11 12:01:41 +1);
        let incident = |le, genre| Incident {
            le,
            genre,
            evenements: 1,
            lignes: Vec::new(),
        };
        // Les paliers refusés à tort au premier essai : l'erreur tombait deux secondes après la mesure.
        let apres = datetime!(2026-12-11 12:01:43 +1);
        assert!(!plantage(&[incident(apres, Genre::ErreurDuPilote)], dernier));
        assert!(plantage(&[incident(apres, Genre::PiloteRelance)], dernier));
        assert!(plantage(&[incident(apres, Genre::ExceptionDeCalcul)], dernier));
        let pendant = datetime!(2026-12-11 12:00:10 +1);
        assert!(plantage(&[incident(pendant, Genre::ErreurDuPilote)], dernier));
        assert!(!plantage(&[], dernier));
    }

    /// Avec le vrai banc, deux passes de huit secondes de calcul vérifié, sans rien régler : `ARIA_APPLI` donne le
    /// chemin de l'exe.
    #[test]
    #[ignore = "fait travailler la carte de ce PC"]
    fn le_vrai_banc_se_lance_et_se_releve() {
        let programme = PathBuf::from(std::env::var("ARIA_APPLI").unwrap());
        let mut banc = Banc::nouveau(programme, ["--banc", "--serveur"].map(str::to_owned).to_vec());
        let options: Vec<String> = ["--calcul", "--duree", "8"].map(str::to_owned).to_vec();
        let mesure = Mesure {
            options: &options,
            fenetre: false,
            avance: Duration::from_secs(2),
            duree: Duration::from_secs(8),
            annoncer: &|_| {},
        };
        let carte = aria_pc::carte_gpu::Carte::ouvrir().unwrap();
        for _ in 0..2 {
            let mut relever = || Echantillon::de(carte.relever());
            let vue = banc.mesurer(&mesure, &mut relever, &AtomicBool::new(false), &mut |_| {});
            println!("{} {:?}", vue.rapport.statut, vue.statistiques);
            assert!(
                vue.rapport.termine() && !vue.rapport.instable(),
                "{:?}",
                vue.rapport
            );
            assert!(vue.statistiques.secondes_actives > 0);
        }
    }
}
