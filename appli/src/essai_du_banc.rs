//! « Tester le banc d'essai » : les contrôles de l'assistant, en court, au réglage que la carte a déjà. Rien n'est écrit
//! sur la carte, donc ni droits administrateur ni installation : un problème se cherche même depuis un exe d'essai.

use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aria_coeur::fenetre::taches::Tache;
use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::journal;
use aria_pc::carte_gpu::Carte;
use aria_reglages::assistant::deroule::{Execution, Passe};
use aria_reglages::assistant::essai::{self, Bilan, Entete, Etape, Ligne, duree_totale};
use aria_reglages::assistant::mesure::Echantillon;
use aria_reglages::assistant::mesurer::{AVANCE_DU_BANC, Annonce, Banc, Mesure};
use aria_reglages::gpu::{Gpu, Reglages};
use aria_reglages::windows_gpu::CarteReelle;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{assistant, bandeau};

const PAS_DE_CARTE: &str = "Aucune carte NVIDIA ne répond : le banc d'essai ne peut pas se tester.";
/// L'intervalle entre deux lectures de la demande d'annulation.
const VEILLE: Duration = Duration::from_millis(100);
/// Après un arrêt brutal du banc, avant de lire les incidents que Windows a notés.
const DELAI_DU_JOURNAL: Duration = Duration::from_secs(3);

/// Le bilan montré par la page, et le rapport qu'elle copie.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EssaiVu {
    #[serde(flatten)]
    pub bilan: Bilan,
    pub rapport: String,
}

/// Le bandeau s'en va avec la passe, quoi qu'il arrive.
struct Bandeau;

impl Drop for Bandeau {
    fn drop(&mut self) {
        bandeau::cacher();
    }
}

/// Joue une étape et relève la carte pendant ce temps. `faites` : les secondes des étapes d'avant ; `reprise` : un second
/// passage, qui ne fait pas avancer la barre.
fn jouer(
    app: &AppHandle,
    tache: &Tache,
    banc: &mut Banc,
    carte: &Carte,
    (etape, passe): (Etape, Passe),
    faites: u32,
    reprise: bool,
) -> Execution {
    let montrer = |secondes: u64| {
        let secondes = if reprise { 0 } else { secondes };
        let part = (f64::from(faites) + secondes as f64) / f64::from(duree_totale());
        if reprise {
            tache.avancer(Some(part), &format!("{} : second passage", etape.nom()));
        } else {
            tache.avancer(Some(part), etape.nom());
        }
    };
    montrer(0);
    let secondes = u64::from(passe.secondes());
    let rendu = matches!(passe, Passe::Rendu { .. });
    let avance = if rendu { AVANCE_DU_BANC } else { Duration::ZERO };
    let _bandeau = rendu.then_some(Bandeau);
    let annoncer = |annonce: Annonce| match annonce {
        _ if !rendu => {}
        Annonce::CliqueSurLeBanc => bandeau::clic(),
        Annonce::Depart => {
            bandeau::mesure(bandeau::ESSAI, etape.nom(), avance.as_secs() + secondes, true);
        }
    };
    let options = passe.options();
    let debut = aria_pc::diagnostic::maintenant();
    let arret = AtomicBool::new(false);
    let finie = AtomicBool::new(false);
    let mesuree = std::thread::scope(|fils| {
        // « Annuler » coupe la passe tout de suite, même pendant que le banc se prépare.
        fils.spawn(|| {
            while !finie.load(Ordering::SeqCst) {
                if tache.annulee() {
                    arret.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(VEILLE);
            }
        });
        let mesuree = banc.mesurer(
            &Mesure {
                options: &options,
                fenetre: rendu,
                avance,
                duree: Duration::from_secs(secondes),
                annoncer: &annoncer,
            },
            &mut || Echantillon::de(carte.relever()),
            &arret,
            &mut |relevees| montrer(relevees),
        );
        finie.store(true, Ordering::SeqCst);
        mesuree
    });
    if rendu {
        assistant::rendre_l_ecran(app, banc);
    }
    if !mesuree.rapport.termine() && !mesuree.rapport.interrompu() {
        // Le temps que Windows écrive ce qui vient de se passer.
        std::thread::sleep(DELAI_DU_JOURNAL);
    }
    let incidents = assistant::incidents_notes_depuis(debut);
    Execution {
        plantage: essai::plantage_pendant(&mesuree.rapport, &incidents, debut + mesuree.dernier_releve),
        rapport: mesuree.rapport,
        statistiques: mesuree.statistiques,
    }
}

/// Les six étapes, dans l'ordre ; après un plantage du pilote ou un arrêt, les suivantes ne se jouent pas.
fn parcourir(
    app: &AppHandle,
    etat: &Etat,
    tache: &Tache,
    carte: &Carte,
    definition: u32,
) -> Result<Bilan, String> {
    let mut banc = assistant::banc()?;
    let mut lignes: Vec<Ligne> = Vec::new();
    let mut faites = 0;
    let mut coupe: Option<&str> = None;
    let mut arrete = false;
    for etape in Etape::TOUTES {
        if let Some(pourquoi) = coupe {
            lignes.push(Ligne::non_testee(etape, pourquoi));
            continue;
        }
        let passe = etape.passe(definition);
        let mut une_passe = |faites, reprise| {
            let execution = jouer(app, tache, &mut banc, carte, (etape, passe), faites, reprise);
            journal::consigner(
                &etat.dossier,
                "banc d'essai",
                &assistant::resume_de_la_passe(&passe, &execution.rapport),
            );
            execution
        };
        let mut execution = une_passe(faites, false);
        faites += passe.secondes();
        let mut ligne = essai::juger(etape, &execution);
        if !tache.annulee() && essai::a_refaire(etape, &execution) {
            let seconde = une_passe(faites, true);
            ligne = essai::rejuger(&execution, &seconde);
            execution = seconde;
        }
        // « Annuler », ou Échap dans la fenêtre du banc.
        arrete = tache.annulee() || execution.rapport.interrompu();
        if ligne.arrete_le_test() {
            coupe = Some("Pas fait : le pilote venait de s'arrêter.");
        } else if arrete {
            coupe = Some("Pas fait : test arrêté avant.");
        }
        lignes.push(ligne);
    }
    Ok(Bilan::de(lignes, arrete))
}

/// Teste le banc d'essai et rend son bilan. La carte travaille, mais aucun de ses réglages ne change.
#[tauri::command(async)]
pub fn tester_le_banc(app: AppHandle, etat: State<'_, Etat>) -> Result<EssaiVu, String> {
    let _essai = assistant::garder_pour_un_essai()?;
    // Une modification déjà partie finit d'abord ; les suivantes sont refusées tant que le test tourne.
    drop(
        crate::optimisation::EN_COURS
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    let carte = Carte::ouvrir().ok_or(PAS_DE_CARTE)?;
    let tache = taches::commencer(&app, "Test du banc d'essai");
    tache.en_grand();
    tache.lecture_seule();
    let quand = aria_pc::diagnostic::maintenant();
    let memoire_occupee: Vec<String> = aria_pc::memoire_video::lire()
        .iter()
        .map(ToString::to_string)
        .collect();
    let (identite, reglage) = CarteReelle::ouvrir()
        .map(|gpu| {
            let reglages = Reglages {
                gpu: &gpu,
                donnees: etat.dossier.racine(),
            };
            (gpu.identite(), reglages.lire().ok().map(|r| r.decrire()))
        })
        .unzip();
    let definition = assistant::definition_de_l_ecran(&app);
    let bilan = match parcourir(&app, &etat, &tache, &carte, definition) {
        Ok(bilan) => bilan,
        Err(e) => {
            tache.finir(Err(e.clone()));
            return Err(e);
        }
    };
    let rapport = essai::rapport(
        &Entete {
            quand,
            version_appli: env!("CARGO_PKG_VERSION"),
            carte: identite.as_ref().map_or("illisible", |i| &i.nom),
            pilote: identite.as_ref().map_or("illisible", |i| &i.pilote),
            windows: &aria_pc::inventaire::windows_en_une_ligne(),
            reglage: reglage.flatten().as_deref(),
            definition,
            memoire_occupee: &memoire_occupee,
        },
        &bilan,
    );
    journal::consigner(&etat.dossier, "banc d'essai", bilan.titre);
    let annulee = tache.annulee();
    tache.finir(if annulee {
        Err(bilan.titre.to_owned())
    } else {
        Ok(bilan.titre.to_owned())
    });
    Ok(EssaiVu { bilan, rapport })
}
