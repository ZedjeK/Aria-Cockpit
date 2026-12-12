//! Le déroulement d'un contrôle de stabilité : choix de la carte, test demandé, verdict. Rien ne s'affiche : une
//! petite fenêtre permet d'arrêter par Échap.
//!
//! En `--vram`, le calcul vérifié tourne d'abord seul (un tiers du temps), à pleine puissance, là où le cœur faute ;
//! puis la mémoire seule, pour une bande passante propre.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
};
use windows::core::{Interface, w};

use crate::appareil::{Choix, Pendant, Resultat, choisir};
use crate::cuda;
use crate::fenetre::{self, Fenetre};
use crate::options::{Controle, Options};
use crate::passe::Rapport;
use crate::stabilite::calcul::{BilanCalcul, bruler};
use crate::stabilite::materiel::Materiel;
use crate::stabilite::memoire::{BilanMemoire, OCTETS_PAR_BLOC, eprouver};
use crate::stabilite::trace::Trace;
use crate::stabilite::transitions::{BilanTransitions, Rythme, traverser};
use crate::stabilite::verdict::{
    MesureCalcul, MesureMemoire, MesureTenseurs, MesureTransitions, Mesures, MotFaux, Stabilite,
};
use crate::stabilite::{occupation, releve};

/// Part de la mémoire vidéo libre testée ; le reste est pour Windows et les autres programmes.
const PART_TESTEE: f64 = 0.7;
/// Mémoire laissée libre sur la carte pendant le test.
const MARGE: u64 = 1 << 30;
/// L'auto-contrôle n'a qu'à retrouver ses erreurs : il est court.
const DUREE_AUTO_CONTROLE: Duration = Duration::from_secs(20);

/// Ce qu'un test rend : ses mesures, à juger, et ce qui complète ensuite le verdict (détails, premières erreurs).
type Issue = (Mesures, Box<dyn FnOnce(&mut Stabilite)>);

/// Le temps et l'envie de continuer : la durée demandée, et Échap.
struct Horloge<'a> {
    ecran: &'a Fenetre,
    depart: Instant,
    duree: Duration,
    arrete: Cell<bool>,
}

impl Horloge<'_> {
    /// Faux dès que l'utilisateur demande l'arrêt.
    fn permis(&self) -> bool {
        if !self.ecran.traiter_les_messages() {
            self.arrete.set(true);
        }
        !self.arrete.get()
    }

    fn avant(&self, limite: Duration) -> bool {
        self.permis() && self.depart.elapsed() < limite
    }

    fn continue_encore(&self) -> bool {
        self.avant(self.duree)
    }
}

/// Mémoire à tester : une part de ce qui est libre, en blocs de 256 Mio entre `minimum` et `maximum`.
fn blocs(libre_pour_nous: u64, libre_sur_la_carte: Option<u64>, minimum: u32, maximum: u32) -> (u32, bool) {
    let voulus = (libre_pour_nous as f64 * PART_TESTEE) as u64;
    // Le budget de Direct3D ignore les autres programmes : on s'en tient aussi à ce qui reste vraiment sur la carte.
    let retenus = libre_sur_la_carte.map_or(voulus, |l| voulus.min(l.saturating_sub(MARGE)));
    let nombre = u32::try_from(retenus / OCTETS_PAR_BLOC)
        .unwrap_or(maximum)
        .clamp(minimum, maximum);
    let reduit = (retenus as f64) < voulus as f64 * 0.8;
    (nombre, reduit)
}

/// Mémoire que Windows accorde à ce processus et qu'il n'utilise pas encore.
#[allow(unsafe_code)]
fn libre_pour_nous(choix: &Choix) -> Resultat<u64> {
    let adaptateur: IDXGIAdapter3 = choix.adaptateur.cast().pendant("la lecture de la mémoire")?;
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY : structure locale remplie par DXGI.
    unsafe { adaptateur.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
        .pendant("la lecture de la mémoire")?;
    Ok(info.Budget.saturating_sub(info.CurrentUsage))
}

fn nombre_de_blocs(choix: &Choix, maximum: u32) -> Resultat<(u32, bool)> {
    Ok(blocs(
        libre_pour_nous(choix)?,
        occupation::libre(choix.luid, choix.memoire_dediee),
        2,
        maximum,
    ))
}

fn gio(octets: u64) -> f64 {
    (octets as f64 / f64::from(1_u32 << 30) * 10.0).round() / 10.0
}

/// Les contrôles par shader et ce qu'on en garde en plus des mesures.
fn calcul_et_memoire(
    choix: &Choix,
    options: &Options,
    avec_memoire: bool,
    horloge: &Horloge<'_>,
    remarques: &mut Vec<String>,
    echecs: &mut Vec<String>,
) -> Resultat<Issue> {
    let materiel = Materiel::nouveau(choix.device.clone())?;
    let calcul_seul = if avec_memoire {
        horloge.duree / 3
    } else {
        horloge.duree
    };
    let mut calcul = BilanCalcul::default();
    if let Err(e) = bruler(&materiel, &mut calcul, options.auto_controle, &mut || {
        horloge.avant(calcul_seul)
    }) {
        echecs.push(format!("calcul vérifié : {e}"));
    }
    let mut memoire = BilanMemoire::default();
    if avec_memoire && echecs.is_empty() && horloge.continue_encore() {
        let (nombre, reduit) = nombre_de_blocs(choix, 64)?;
        if reduit {
            remarques.push(format!(
                "Mémoire vidéo occupée par d'autres programmes : test réduit à {:.2} Gio. Ferme-les (LLM, jeu) pour tester toute la carte.",
                f64::from(nombre) * 0.25
            ));
        }
        if let Err(e) = eprouver(
            &materiel,
            &mut memoire,
            nombre,
            options.auto_controle,
            &mut || horloge.continue_encore(),
        ) {
            echecs.push(format!("test mémoire : {e}"));
        }
    }
    let mesures = Mesures {
        calcul: Some(MesureCalcul {
            executions: calcul.executions,
            ecarts: calcul.ecarts,
        }),
        memoire: avec_memoire.then_some(MesureMemoire {
            passes: memoire.passes,
            mots_faux: memoire.fautes.mots,
            bits_faux: memoire.fautes.bits,
            precedente_go_s: options.precedente_go_s,
        }),
        ..Mesures::default()
    };
    let testee = gio(memoire.octets);
    let premieres = memoire.fautes.premiers;
    Ok((
        mesures,
        Box::new(move |r: &mut Stabilite| {
            r.phase_calcul_seul_s = if avec_memoire {
                (calcul_seul.as_secs_f64() * 10.0).round() / 10.0
            } else {
                0.0
            };
            r.memoire_testee_gio = testee;
            r.iterations_calcul = calcul.iterations;
            r.fils_fautifs_distincts = calcul.fils.len();
            r.premieres_erreurs = premieres;
            r.premiers_ecarts_calcul = calcul.premiers;
        }),
    ))
}

/// Les cœurs Tensor. Impossible ici (pas de CUDA, carte avant Turing…) : « non testé », jamais « instable ».
fn tenseurs(
    choix: &Choix,
    options: &Options,
    horloge: &Horloge<'_>,
    remarques: &mut Vec<String>,
    echecs: &mut Vec<String>,
) -> Issue {
    let mut bilan = cuda::Bilan::default();
    let mut non_testes = None;
    match cuda::Contexte::ouvrir(Some(choix.luid)) {
        Ok(mut contexte) => {
            let capacite = contexte.capacite();
            remarques.push(format!(
                "Cœurs Tensor testés sur {} (capacité de calcul {}.{}).",
                contexte.nom(),
                capacite / 10,
                capacite % 10
            ));
            match cuda::tester_tensor(&mut contexte, options.auto_controle, &mut bilan, || {
                horloge.continue_encore()
            }) {
                Ok(()) => {}
                Err(cuda::Erreur::Indisponible(pourquoi)) => non_testes = Some(pourquoi),
                Err(e) => echecs.push(format!("cœurs Tensor : {e}.")),
            }
        }
        Err(cuda::Erreur::Indisponible(pourquoi)) => non_testes = Some(pourquoi),
        Err(e) => echecs.push(format!("cœurs Tensor : {e}.")),
    }
    let tenseurs = match non_testes {
        Some(pourquoi) => Some(MesureTenseurs::NonTestes(pourquoi)),
        None => (bilan.executions > 0 || bilan.faute_vue.is_some()).then_some(MesureTenseurs::Testes {
            executions: bilan.executions,
            faux: bilan.elements_faux,
            faute_vue: bilan.faute_vue,
        }),
    };
    let mesures = Mesures {
        tenseurs,
        ..Mesures::default()
    };
    (
        mesures,
        Box::new(move |r: &mut Stabilite| {
            r.debit_tenseurs_tops =
                (bilan.tops_median > 0.0).then(|| (bilan.tops_median * 10.0).round() / 10.0);
            r.warps_tenseurs_fautifs = bilan.warps_fautifs.len();
            r.premiers_ecarts_tenseurs = bilan
                .premiers
                .iter()
                .map(|e| {
                    MotFaux::nouveau(
                        e.position as u64,
                        u32::from_ne_bytes(e.attendu.to_ne_bytes()),
                        u32::from_ne_bytes(e.obtenu.to_ne_bytes()),
                    )
                })
                .collect();
        }),
    )
}

/// Les transitions, pendant qu'un fil à part relève l'état de la carte.
fn transitions(
    choix: &Choix,
    options: &Options,
    horloge: &Horloge<'_>,
    remarques: &mut Vec<String>,
    echecs: &mut Vec<String>,
) -> Resultat<Issue> {
    let materiel = Materiel::nouveau(choix.device.clone())?;
    let (nombre, _) = nombre_de_blocs(choix, 8)?;
    // L'auto-contrôle ne cherche qu'à voir ses erreurs, pas à faire changer la carte d'état : cycle court.
    let seconde = Duration::from_secs(if options.auto_controle { 1 } else { 3 });
    let rythme = Rythme {
        repos: seconde,
        phase: seconde,
    };
    let mut bilan = BilanTransitions::default();
    let tourner = AtomicBool::new(true);
    let trace: Option<Trace> = std::thread::scope(|fils| {
        let relevant = fils.spawn(|| releve::suivre(&choix.carte.nom, &tourner));
        if let Err(e) = traverser(
            &materiel,
            &mut bilan,
            nombre,
            rythme,
            options.auto_controle,
            &mut || horloge.continue_encore(),
        ) {
            echecs.push(format!("transitions : {e}"));
        }
        tourner.store(false, Ordering::Relaxed);
        relevant.join().ok().flatten()
    });

    remarques.push(match &trace {
        None => "Transitions : l'état de la carte n'a pas pu être relevé (nvml.dll indisponible).".to_owned(),
        Some(t) => format!(
            "Transitions : états observés {}, cœur {} MHz, mémoire {} MHz, {} changement(s) d'état ou de fréquence mémoire.",
            if t.etats().is_empty() {
                "aucun".to_owned()
            } else {
                t.etats().join("/")
            },
            t.plage_coeur().unwrap_or_else(|| "?".to_owned()),
            t.plage_memoire().unwrap_or_else(|| "?".to_owned()),
            t.changements()
        ),
    });
    let tente = bilan.executions > 0 || bilan.cycles > 0 || bilan.fautes.mots > 0;
    let mesures = Mesures {
        transitions: tente.then(|| MesureTransitions {
            cycles: bilan.cycles,
            mots_faux: bilan.fautes.mots,
            ecarts: bilan.ecarts,
            changements_etat: trace.as_ref().map(Trace::changements),
        }),
        ..Mesures::default()
    };
    Ok((
        mesures,
        Box::new(move |r: &mut Stabilite| {
            r.memoire_testee_gio = gio(bilan.octets);
            r.bits_faux = bilan.fautes.bits;
            r.iterations_calcul = bilan.iterations;
            if let Some(trace) = trace {
                r.etats_observes = trace.etats();
                r.plage_coeur_mhz = trace.plage_coeur();
                r.plage_memoire_mhz = trace.plage_memoire();
            }
            r.phases_transitions = bilan.phases;
            r.premieres_erreurs = bilan.fautes.premiers;
            r.premiers_ecarts_calcul = bilan.premiers_ecarts;
        }),
    ))
}

/// Joue le contrôle demandé et range son verdict dans le rapport. `Ok(false)` si l'utilisateur arrête avant la fin.
///
/// # Errors
/// Pas de carte Direct3D 12, ou refus de Windows avant que le test ne commence.
pub(crate) fn controler(
    controle: Controle,
    options: &Options,
    rapport: &mut Rapport,
    hote: Option<&Fenetre>,
) -> Resultat<bool> {
    fenetre::rester_eveille();
    // Lancé seul, le contrôle ouvre sa petite fenêtre pour qu'Échap l'arrête.
    let petite = match hote {
        Some(_) => None,
        None => Some(Fenetre::ouvrir(
            w!("Aria Bench · contrôle de stabilité"),
            false,
            true,
        )?),
    };
    let ecran = hote.or(petite.as_ref()).ok_or("La fenêtre du contrôle manque.")?;
    let choix = choisir()?;
    rapport.carte = Some(choix.carte.clone());
    rapport.contexte = Some(fenetre::contexte());

    let horloge = Horloge {
        ecran,
        depart: Instant::now(),
        duree: if options.auto_controle {
            DUREE_AUTO_CONTROLE
        } else {
            options.duree
        },
        arrete: Cell::new(false),
    };
    let mut echecs = Vec::new();
    let remarques = &mut rapport.remarques;
    let (mesures, completer) = match controle {
        Controle::Calcul => calcul_et_memoire(&choix, options, false, &horloge, remarques, &mut echecs)?,
        Controle::Memoire => calcul_et_memoire(&choix, options, true, &horloge, remarques, &mut echecs)?,
        Controle::Tenseurs => tenseurs(&choix, options, &horloge, remarques, &mut echecs),
        Controle::Transitions => transitions(&choix, options, &horloge, remarques, &mut echecs)?,
    };

    let mut stabilite = Stabilite::conclure(
        controle,
        options.auto_controle,
        &mesures,
        &echecs,
        horloge.duree.as_secs_f64(),
        horloge.depart.elapsed().as_secs_f64(),
    );
    completer(&mut stabilite);
    rapport.remarques.push(stabilite.resume());
    rapport.erreurs.extend(echecs);
    rapport.stabilite = Some(stabilite);
    Ok(!horloge.arrete.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_memoire_testee_laisse_leur_place_aux_autres_programmes() {
        let gio = 1_u64 << 30;
        // 16 Gio libres pour nous et sur la carte : 70 %, soit 44 blocs.
        assert_eq!(blocs(16 * gio, Some(16 * gio), 2, 64), (44, false));
        // Un LLM occupe la carte : il ne reste que 4 Gio, dont 1 de marge.
        assert_eq!(blocs(16 * gio, Some(4 * gio), 2, 64), (12, true));
        // Compteur illisible : le budget de Direct3D seul.
        assert_eq!(blocs(16 * gio, None, 2, 8), (8, false));
        // Carte pleine : au moins deux blocs.
        assert_eq!(blocs(16 * gio, Some(0), 2, 64), (2, true));
    }
}
