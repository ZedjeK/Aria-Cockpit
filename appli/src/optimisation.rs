//! « Optimisation » et « Restauration » : lire les réglages, appliquer ceux qu'on a cochés, remettre une sauvegarde.
//! L'interface ne donne que des identifiants : valeurs et cibles sont relues ici, au moment d'agir.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::profil::Profil;
use aria_reglages::catalogue::catalogue;
use aria_reglages::moteur::{self, Ligne, Reglage, Resume};
use aria_reglages::sauvegarde;
use aria_reglages::session::{self, Bilan, Contexte, Restaurable, Statut};
use aria_reglages::systeme::Systeme;
use aria_reglages::windows_reel::Windows;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::droits::DeLInterface;
use crate::mon_pc;

/// Une seule modification du PC à la fois.
pub(crate) static EN_COURS: Mutex<()> = Mutex::new(());

/// Le plus d'identifiants qu'une demande peut porter.
const CHOIX_MAX: usize = 500;

fn dossier(etat: &Etat) -> PathBuf {
    etat.dossier.racine().join("Sauvegardes")
}

fn verifier_les_choix(ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        return Err("Rien n'est coché.".to_owned());
    }
    if ids.len() > CHOIX_MAX || ids.iter().any(|i| i.len() > 400) {
        return Err("Demande refusée.".to_owned());
    }
    Ok(())
}

/// Les réglages de ce PC. Plusieurs secondes sur certains PC : à préparer dans la tâche, sinon sa carte « en cours »
/// ne paraît qu'une fois le plus long passé.
fn reglages_de(profil: &Profil, etat: &Etat) -> Vec<Box<dyn Reglage>> {
    catalogue(profil, &Windows, etat.dossier.racine())
}

/// Chaque réglage face à ce PC. Lecture seule.
#[tauri::command(async)]
pub fn plan_des_reglages(app: AppHandle, etat: State<'_, Etat>) -> Result<Vec<Resume>, String> {
    let analyse = mon_pc::analyse(&app, &etat, false)?;
    taches::suivre(&app, "Lecture des réglages", |tache| {
        tache.en_grand();
        tache.lecture_seule();
        tache.sans_annulation();
        tache.avancer(None, "recherche des réglages de ce PC");
        let reglages = reglages_de(&analyse.profil, &etat);
        tache.avancer(None, "comparaison avec ce qui est conseillé");
        Ok(moteur::planifier(&reglages, &DeLInterface::nouveau(&app))
            .iter()
            .map(Ligne::resume)
            .collect())
    })
}

/// Fait une modification : seule, suivie dans une tâche, notée au journal.
fn modifier(
    app: &AppHandle,
    etat: &Etat,
    libelle: &str,
    agir: impl FnOnce(&Contexte<'_>, &mut dyn FnMut(usize, usize, &str)) -> Bilan,
) -> Bilan {
    let _seule = EN_COURS.lock().unwrap_or_else(PoisonError::into_inner);
    let tache = taches::commencer(app, libelle);
    tache.en_grand();
    tache.sans_annulation();
    tache.avancer(None, "relecture des réglages de ce PC");
    let dossier = dossier(etat);
    let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
    let contexte = Contexte {
        dossier: &dossier,
        quand: aria_pc::diagnostic::maintenant(),
        ordinateur: &ordinateur,
    };
    let bilan = agir(&contexte, &mut |fait, total, texte| {
        tache.avancer(Some(fait as f64 / total.max(1) as f64), texte);
    });
    let echecs = bilan
        .resultats
        .iter()
        .filter(|r| r.statut == Statut::Echec)
        .count();
    for r in &bilan.resultats {
        let issue = r
            .erreur
            .as_deref()
            .map_or_else(|| "fait".to_owned(), |e| format!("échec : {e}"));
        let ligne = format!("{} : {} → {} ({issue})", r.nom, r.avant, r.apres);
        journal::consigner(&etat.dossier, "réglage", &ligne);
    }
    let resume = bilan.erreur.clone().unwrap_or_else(|| {
        format!(
            "{libelle} : {} réglage(s) modifié(s), {echecs} échec(s)",
            bilan.resultats.len() - echecs
        )
    });
    journal::consigner(&etat.dossier, "réglages", &resume);
    tache.finir(if bilan.erreur.is_some() {
        Err(resume)
    } else {
        Ok(resume)
    });
    bilan
}

/// Applique les réglages cochés, après sauvegarde de leurs valeurs.
#[tauri::command(async)]
pub fn appliquer_les_reglages(
    app: AppHandle,
    etat: State<'_, Etat>,
    ids: Vec<String>,
) -> Result<Bilan, String> {
    crate::assistant::libre()?;
    verifier_les_choix(&ids)?;
    let analyse = mon_pc::analyse(&app, &etat, false)?;
    Ok(modifier(&app, &etat, "Optimisation", |contexte, progres| {
        let reglages = reglages_de(&analyse.profil, &etat);
        // Relus maintenant : l'état a pu changer depuis l'affichage de la page.
        let windows = DeLInterface::nouveau(&app);
        let lignes: Vec<Ligne<'_>> = moteur::planifier(&reglages, &windows)
            .into_iter()
            .filter(|l| l.a_changer() && ids.contains(&l.reglage.fiche().id))
            .collect();
        session::appliquer(contexte, &windows, &lignes, "Avant optimisation", progres)
    }))
}

/// Une sauvegarde, en résumé.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeSauvegarde {
    pub nom: String,
    pub quand: String,
    pub motif: String,
    pub ordinateur: String,
    pub nombre: usize,
}

#[tauri::command(async)]
pub fn lister_les_sauvegardes(etat: State<'_, Etat>) -> Vec<ResumeSauvegarde> {
    let dossier = dossier(&etat);
    sauvegarde::lister(&dossier)
        .into_iter()
        .filter_map(|nom| {
            let s = sauvegarde::charger(&dossier, &nom).ok()?;
            Some(ResumeSauvegarde {
                quand: s
                    .created_at
                    .chars()
                    .take(19)
                    .collect::<String>()
                    .replace('T', " "),
                motif: s.reason,
                ordinateur: s.computer,
                nombre: s.entries.len(),
                nom,
            })
        })
        .collect()
}

/// Ce qu'une sauvegarde contient et ce qui peut en être remis.
#[tauri::command(async)]
pub fn examiner_la_sauvegarde(
    app: AppHandle,
    etat: State<'_, Etat>,
    nom: String,
) -> Result<Vec<Restaurable>, String> {
    let sauvegarde = sauvegarde::charger(&dossier(&etat), &nom)?;
    let analyse = mon_pc::analyse(&app, &etat, false)?;
    taches::suivre(&app, "Lecture de la sauvegarde", |tache| {
        tache.en_grand();
        tache.lecture_seule();
        tache.sans_annulation();
        tache.avancer(None, "comparaison avec les réglages de ce PC");
        Ok(session::examiner(
            &reglages_de(&analyse.profil, &etat),
            &DeLInterface::nouveau(&app),
            &sauvegarde,
        ))
    })
}

/// Remet les valeurs d'une sauvegarde ; les valeurs actuelles sont sauvegardées à leur tour.
#[tauri::command(async)]
pub fn restaurer_la_sauvegarde(
    app: AppHandle,
    etat: State<'_, Etat>,
    nom: String,
    ids: Vec<String>,
) -> Result<Bilan, String> {
    crate::assistant::libre()?;
    verifier_les_choix(&ids)?;
    let sauvegarde = sauvegarde::charger(&dossier(&etat), &nom)?;
    let analyse = mon_pc::analyse(&app, &etat, false)?;
    Ok(modifier(&app, &etat, "Restauration", |contexte, progres| {
        let reglages = reglages_de(&analyse.profil, &etat);
        let windows = DeLInterface::nouveau(&app);
        session::restaurer(contexte, &windows, &reglages, &sauvegarde, &ids, progres)
    }))
}

/// Un point de restauration Windows, à la demande.
#[tauri::command(async)]
pub fn creer_un_point_de_restauration(app: AppHandle, etat: State<'_, Etat>) -> Result<String, String> {
    let _seule = EN_COURS.lock().unwrap_or_else(PoisonError::into_inner);
    taches::suivre(&app, "Point de restauration", |tache| {
        tache.en_grand();
        tache.sans_annulation();
        tache.avancer(None, "Windows crée le point");
        let (cree, message) =
            DeLInterface::nouveau(&app).point_de_restauration("Aria Cockpit - à la demande");
        journal::consigner(&etat.dossier, "restauration", &message);
        if cree { Ok(message) } else { Err(message) }
    })
}
