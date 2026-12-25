//! La page « Réglage GPU » et la reprise au démarrage. L'interface ne propose rien que Rust ne revérifie : les
//! valeurs d'un réglage passent par les bornes d'Aria avant d'atteindre la carte.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::PoisonError;
use std::time::Duration;

use aria_coeur::fenetre::Etat;
use aria_coeur::journal;
use aria_pc::incidents::{self, IncidentVu};
use aria_pc::rapport_incidents::{self, Entree};
use aria_pc::reglage_gpu::{EtatGpu, Identite, Limites};
use aria_reglages::assistant::equilibre::Equilibre;
use aria_reglages::assistant::interruption;
use aria_reglages::gpu::{Moment, Reglages};
use aria_reglages::windows_gpu::{CarteReelle, commande_de_la_tache};
use aria_reglages::{fichiers, incidents_notes};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::droits::CarteConfiee;

const PAS_DE_CARTE: &str =
    "Aucune carte NVIDIA réglable : il faut une carte récente avec son pilote installé.";
const JOURS: u32 = 30;
const INCIDENTS_MAX: usize = 50;
/// Le journal des réglages, lu en entier pour dire ce qui était en place à chaque incident.
const JOURNAL: &str = "gpu-profile.log";
const JOURNAL_MAX: u64 = 2 * 1024 * 1024;

/// Les lignes du journal des réglages, les plus anciennes d'abord ; aucune s'il ne se lit pas.
fn lignes_du_journal(donnees: &std::path::Path) -> Vec<String> {
    fichiers::lire_borne(donnees, JOURNAL, JOURNAL_MAX)
        .map(|t| {
            t.trim_start_matches('\u{feff}')
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Agit sur la carte, une seule modification du PC à la fois.
fn avec<T>(
    app: &AppHandle,
    etat: &Etat,
    agir: impl FnOnce(&Reglages<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let carte = CarteConfiee::nouvelle(CarteReelle::ouvrir().ok_or(PAS_DE_CARTE)?, app);
    agir(&Reglages {
        gpu: &carte,
        donnees: etat.dossier.racine(),
    })
}

/// Agit sur la carte et note au journal ce qui a été fait, ou refusé.
fn modifier(
    app: &AppHandle,
    etat: &Etat,
    quoi: &str,
    agir: impl FnOnce(&Reglages<'_>, Moment<'_>) -> Result<(), String>,
) -> Result<(), String> {
    crate::assistant::libre()?;
    let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
    let moment = Moment {
        quand: aria_pc::diagnostic::maintenant(),
        ordinateur: &ordinateur,
    };
    let issue = avec(app, etat, |r| agir(r, moment));
    let ligne = match &issue {
        Ok(()) => quoi.to_owned(),
        Err(e) => format!("{quoi} : échec : {e}"),
    };
    journal::consigner(&etat.dossier, "réglage GPU", &ligne);
    issue
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilVu {
    pub nom: String,
    pub etat: EtatGpu,
    pub texte: String,
    pub details: String,
}

/// Le dernier résultat d'Équilibre, tant qu'il n'est pas dans les profils.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatVu {
    pub nom: String,
    pub texte: String,
    pub details: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueReglage {
    pub identite: Identite,
    /// Les bornes que la page propose : celles de la carte, resserrées par Aria.
    pub bornes: Limites,
    pub actuel: EtatGpu,
    pub actuel_texte: String,
    pub origine_texte: Option<String>,
    pub autre_carte: Option<String>,
    pub profils: Vec<ProfilVu>,
    pub resultat_a_enregistrer: Option<ResultatVu>,
    pub incidents: Vec<IncidentVu>,
    pub conseil: Option<String>,
    /// La tâche de démarrage manque ou lance un autre exe.
    pub tache_a_reparer: Option<String>,
    /// Pourquoi « Garder au démarrage » n'est pas possible.
    pub demarrage_impossible: Option<String>,
    /// L'overclock de NVIDIA App, quand il est actif : il se superpose au réglage d'Aria.
    pub nvidia_app: Option<String>,
}

/// La tâche voulue est-elle bien là, et lance-t-elle cet exe ?
fn etat_de_la_tache(voulue: bool) -> Option<String> {
    if !voulue {
        return None;
    }
    let Some(commande) = commande_de_la_tache() else {
        return Some("La tâche de démarrage a disparu : le réglage ne sera pas reposé.".to_owned());
    };
    let exe = std::env::current_exe().ok()?;
    (!commande.eq_ignore_ascii_case(&exe.to_string_lossy()))
        .then(|| format!("La tâche de démarrage lance encore « {commande} », un ancien emplacement."))
}

/// La carte, son réglage, les profils et les incidents du pilote. Lecture seule.
#[tauri::command(async)]
pub fn etat_du_reglage_gpu(app: AppHandle, etat: State<'_, Etat>) -> Result<VueReglage, String> {
    let incidents = incidents::lire(JOURS);
    avec(&app, &etat, |r| {
        let bornes = r
            .gpu
            .limites()
            .ok_or("Les plages de la carte ne se lisent pas.")?
            .prudentes();
        let actuel = r.lire()?;
        let pose = r.pose();
        let identite = r.gpu.identite();
        let enregistres = r.profils();
        let resultat_a_enregistrer = Equilibre::charger(r.donnees, &identite)
            .and_then(|e| e.a_enregistrer(&enregistres))
            .filter(|p| bornes.permet(&p.etat).is_ok())
            .map(|p| ResultatVu {
                nom: p.nom,
                texte: p.etat.decrire(),
                details: p.note,
            });
        let profils = enregistres
            .into_iter()
            .filter_map(|p| {
                let etat = EtatGpu::depuis_brut(&p.state)?;
                let change = !p.driver_version.is_empty() && p.driver_version != identite.pilote;
                let details = [
                    p.at.chars().take(10).collect::<String>(),
                    format!(
                        "pilote {}{}",
                        p.driver_version,
                        if change { " (changé depuis)" } else { "" }
                    ),
                    p.note,
                ]
                .join(" · ");
                Some(ProfilVu {
                    nom: p.name,
                    texte: etat.decrire(),
                    etat,
                    details,
                })
            })
            .collect();
        Ok(VueReglage {
            conseil: pose
                .as_ref()
                .and_then(|p| p.pose_le())
                .and_then(|le| incidents::conseil(&incidents, le, &actuel)),
            tache_a_reparer: etat_de_la_tache(
                pose.as_ref()
                    .and_then(|p| p.actuel())
                    .is_some_and(|e| e.au_demarrage),
            ),
            demarrage_impossible: r.gpu.tache_possible().err(),
            origine_texte: r.origine().map(|o| o.decrire()),
            autre_carte: r.autre_carte(),
            incidents: {
                let journal = lignes_du_journal(r.donnees);
                let notes = incidents_notes::charger(r.donnees);
                incidents
                    .iter()
                    .rev()
                    .take(INCIDENTS_MAX)
                    .map(|i| {
                        let mut vu = IncidentVu::from(i);
                        vu.reglage = rapport_incidents::reglage_a(&journal, i.le);
                        vu.note = notes.get(&vu.cle).cloned().unwrap_or_default();
                        vu
                    })
                    .collect()
            },
            nvidia_app: aria_pc::nvidia_app::lire()
                .ok()
                .flatten()
                .and_then(|reglage| reglage.decrire()),
            actuel_texte: actuel.decrire(),
            actuel,
            bornes,
            identite,
            profils,
            resultat_a_enregistrer,
        })
    })
}

/// Garde ce que la personne faisait pendant un incident (une note vide l'efface).
#[tauri::command(async)]
pub fn noter_un_incident(etat: State<'_, Etat>, cle: String, note: String) -> Result<(), String> {
    incidents_notes::noter(etat.dossier.racine(), &cle, &note)
}

/// Le rapport d'incidents du pilote, en Markdown, à coller dans une IA : rien d'identifiant. Lecture seule.
#[tauri::command(async)]
pub fn rapport_des_incidents(app: AppHandle, etat: State<'_, Etat>) -> Result<String, String> {
    let les_incidents = incidents::lire(JOURS);
    avec(&app, &etat, |r| {
        let identite = r.gpu.identite();
        let actuel = r.lire().ok().map(|e| e.decrire());
        let usine = r.origine().map(|o| o.decrire());
        let pose_le = r.pose().and_then(|p| p.pose_le());
        let equilibre = Equilibre::charger(r.donnees, &identite)
            .and_then(|e| e.reglage().map(|g| format!("{} : {}", e.jour(), g.decrire())))
            .map(|texte| format!("du {texte}"));
        let profils: Vec<(String, String)> = r
            .profils()
            .into_iter()
            .filter_map(|p| Some((p.name, EtatGpu::depuis_brut(&p.state)?.decrire())))
            .collect();
        let courbe = crate::ventilation::courbe_en_place();
        let journal = lignes_du_journal(r.donnees);
        let notes = incidents_notes::charger(r.donnees);
        let windows = aria_pc::inventaire::windows_en_une_ligne();
        Ok(rapport_incidents::construire(&Entree {
            genere_le: aria_pc::diagnostic::maintenant(),
            version_appli: env!("CARGO_PKG_VERSION"),
            carte: &identite.nom,
            pilote: &identite.pilote,
            windows: &windows,
            en_place: actuel.as_deref(),
            pose_le,
            usine: usine.as_deref(),
            equilibre: equilibre.as_deref(),
            courbe: courbe.as_deref(),
            profils: &profils,
            journal: &journal,
            incidents: &les_incidents,
            notes: &notes,
            jours: JOURS,
        }))
    })
}

/// Pose le réglage des curseurs, après sauvegarde de l'état d'avant.
#[tauri::command(async)]
pub fn appliquer_le_reglage_gpu(app: AppHandle, etat: State<'_, Etat>, cible: EtatGpu) -> Result<(), String> {
    modifier(
        &app,
        &etat,
        &format!("Réglage : {}", cible.decrire()),
        |r, moment| {
            r.gpu
                .limites()
                .ok_or("Les plages de la carte ne se lisent pas.")?
                .prudentes()
                .permet(&cible)?;
            r.appliquer(moment, &cible, true)?;
            // Un réglage posé à la main : la proposition d'après interruption n'a plus d'objet.
            interruption::effacer(r.donnees);
            Ok(())
        },
    )
}

#[tauri::command(async)]
pub fn revenir_au_reglage_d_origine(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    modifier(&app, &etat, "Retour au réglage d'origine", |r, moment| {
        r.revenir_d_origine(moment)?;
        interruption::effacer(r.donnees);
        Ok(())
    })
}

#[tauri::command(async)]
pub fn oublier_le_reglage_gpu(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    modifier(&app, &etat, "Réglage oublié", |r, moment| {
        r.oublier(moment.quand)
    })
}

#[tauri::command(async)]
pub fn enregistrer_un_profil_gpu(
    app: AppHandle,
    etat: State<'_, Etat>,
    nom: String,
    cible: EtatGpu,
) -> Result<(), String> {
    avec(&app, &etat, |r| {
        r.gpu
            .limites()
            .ok_or("Les plages de la carte ne se lisent pas.")?
            .prudentes()
            .permet(&cible)?;
        r.enregistrer_profil(aria_pc::diagnostic::maintenant(), &nom, &cible, "Réglage manuel")
    })
}

/// Range le dernier résultat d'Équilibre dans les profils, avec sa mesure et sa validation. Rien n'est posé sur la carte.
#[tauri::command(async)]
pub fn enregistrer_l_equilibre_gpu(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    avec(&app, &etat, |r| {
        let resultat = Equilibre::charger(r.donnees, &r.gpu.identite())
            .and_then(|e| e.a_enregistrer(&r.profils()))
            .ok_or(
                "Aucun résultat d'Équilibre à enregistrer : il est déjà dans tes profils, ou illisible.",
            )?;
        r.gpu
            .limites()
            .ok_or("Les plages de la carte ne se lisent pas.")?
            .prudentes()
            .permet(&resultat.etat)?;
        r.enregistrer_profil(
            aria_pc::diagnostic::maintenant(),
            &resultat.nom,
            &resultat.etat,
            &resultat.note,
        )
    })
}

#[tauri::command(async)]
pub fn supprimer_un_profil_gpu(app: AppHandle, etat: State<'_, Etat>, nom: String) -> Result<(), String> {
    avec(&app, &etat, |r| r.supprimer_profil(&nom))
}

/// Recrée la tâche de démarrage vers cet exe, quand un réglage doit être reposé.
#[tauri::command(async)]
pub fn reparer_la_tache_gpu(app: AppHandle, etat: State<'_, Etat>) -> Result<(), String> {
    modifier(&app, &etat, "Tâche de démarrage recréée", |r, _| {
        if r.pose().and_then(|p| p.actuel()).is_some_and(|e| e.au_demarrage) {
            r.gpu.creer_la_tache()
        } else {
            Err("Aucun réglage n'est gardé au démarrage.".to_owned())
        }
    })
}

/// Lancé par la tâche planifiée à l'ouverture de session : ni fenêtre ni socle.
pub fn au_demarrage() -> ExitCode {
    // En administrateur et hors du socle : aucune jonction posée sans droits n'est suivie.
    let _ = aria_coeur::reserve::windows::refuser_les_redirections();
    let Some(profil) = std::env::var_os("USERPROFILE") else {
        return ExitCode::FAILURE;
    };
    let donnees = PathBuf::from(profil).join(".Aria-Cockpit");
    // Le pilote peut tarder à répondre à l'ouverture de session.
    for _ in 0..12 {
        if let Some(carte) = CarteReelle::ouvrir() {
            let reglages = Reglages {
                gpu: &carte,
                donnees: &donnees,
            };
            return match reglages.reappliquer(aria_pc::diagnostic::maintenant()) {
                Ok(_) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    let _ = aria_reglages::fichiers::ajouter(
        &donnees,
        "gpu-profile.log",
        "Pilote NVIDIA inaccessible : réglage non réappliqué.",
    );
    ExitCode::FAILURE
}
