//! La stabilité quand la carte change d'état. Un contrôle à pleine charge ne traverse jamais les états bas : la
//! fréquence mémoire et la tension du cœur y sont ailleurs, et c'est là qu'un décalage mémoire ou un undervolt (qui
//! décale toute la courbe) peut faire fauter une carte qui tient à pleine charge. Chaque cycle : la mémoire est
//! écrite, la carte se repose, la mémoire est relue, puis des rafales de calcul vérifié à 5, 20, 50 et 100 % de
//! charge, la mémoire étant relue après chacune.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::D3D12_COMMAND_LIST_TYPE_DIRECT;

use crate::appareil::Resultat;
use crate::stabilite::calcul::{Calcul, Genre};
use crate::stabilite::materiel::{Materiel, Voie, cases};
use crate::stabilite::memoire::{Fautes, Zone, graine};
use crate::stabilite::verdict::{MotFaux, Phase};

const REPOS: &str = "repos";
/// Les phases de charge d'un cycle : nom et part du temps occupée.
const CHARGES: [(&str, f64); 4] = [
    ("charge 5 %", 0.05),
    ("charge 20 %", 0.20),
    ("charge 50 %", 0.50),
    ("pleine charge", 1.0),
];
const PERIODE: Duration = Duration::from_millis(100);
/// Des exécutions courtes : la part de temps occupée se règle finement, même quand la carte tourne au ralenti.
const DUREE_VISEE: Duration = Duration::from_millis(1);
const EXECUTIONS_A_PLEINE_CHARGE: u32 = 40;

/// Les durées d'un cycle.
#[derive(Clone, Copy)]
pub(crate) struct Rythme {
    /// Repos entre l'écriture et la relecture : le temps que le pilote redescende.
    pub(crate) repos: Duration,
    pub(crate) phase: Duration,
}

/// Ce que les cycles ont donné.
pub(crate) struct BilanTransitions {
    pub(crate) cycles: u64,
    pub(crate) executions: u64,
    pub(crate) ecarts: u64,
    pub(crate) fautes: Fautes,
    pub(crate) premiers_ecarts: Vec<MotFaux>,
    pub(crate) iterations: u32,
    pub(crate) octets: u64,
    /// Le repos puis les charges, dans l'ordre d'un cycle.
    pub(crate) phases: Vec<Phase>,
}

impl Default for BilanTransitions {
    fn default() -> Self {
        Self {
            cycles: 0,
            executions: 0,
            ecarts: 0,
            fautes: Fautes::default(),
            premiers_ecarts: Vec::new(),
            iterations: 0,
            octets: 0,
            phases: std::iter::once(REPOS)
                .chain(CHARGES.iter().map(|(nom, _)| *nom))
                .map(|nom| Phase {
                    phase: nom.to_owned(),
                    ..Phase::default()
                })
                .collect(),
        }
    }
}

impl BilanTransitions {
    fn noter(&mut self, rang: usize, executions: u64, ecarts: u64, mots_faux: u64) {
        if let Some(phase) = self.phases.get_mut(rang) {
            phase.executions += executions;
            phase.ecarts += ecarts;
            phase.mots_faux += mots_faux;
        }
    }
}

/// Tout ce qu'un cycle manipule.
struct Banc<'a> {
    materiel: &'a Materiel,
    voie: Voie,
    zone: Zone,
    calcul: Calcul,
}

impl Banc<'_> {
    fn comparer(&mut self, bilan: &mut BilanTransitions, nombre: u32) -> Resultat<u64> {
        let mots = self
            .calcul
            .executer(self.materiel, &mut self.voie, Genre::Controle, nombre)?;
        let ecarts = mots.first().copied().unwrap_or(0);
        let place = 16_usize.saturating_sub(bilan.premiers_ecarts.len());
        bilan.premiers_ecarts.extend(
            cases(&mots, ecarts)
                .take(place)
                .map(|(fil, attendu, relu)| MotFaux::nouveau(fil.into(), attendu, relu)),
        );
        Ok(ecarts.into())
    }

    /// Relit toute la mémoire après la phase donnée.
    fn relire(&mut self, bilan: &mut BilanTransitions, rang: usize, graine: u32) -> Resultat<()> {
        let compteurs = self.zone.relire(self.materiel, &mut self.voie, graine, false)?;
        let faux = bilan.fautes.ajouter(&compteurs);
        bilan.noter(rang, 0, 0, faux);
        Ok(())
    }

    /// Des rafales de calcul vérifié au rapport cyclique demandé : sur chaque période de 100 ms, la carte calcule
    /// pendant la part voulue, puis se repose. La part se compte en temps et non en nombre d'exécutions : une carte
    /// descendue à basse fréquence n'est pas plus chargée pour autant, et peut y rester.
    fn rafales(
        &mut self,
        bilan: &mut BilanTransitions,
        rang: usize,
        charge: f64,
        phase: Duration,
        continuer: &mut dyn FnMut() -> bool,
    ) -> Resultat<()> {
        let occupe = PERIODE.mul_f64(charge);
        let depart = Instant::now();
        while depart.elapsed() < phase && continuer() {
            let debut = Instant::now();
            let (mut executions, mut ecarts) = (0_u64, 0_u64);
            if charge >= 1.0 {
                ecarts = self.comparer(bilan, EXECUTIONS_A_PLEINE_CHARGE)?;
                executions = EXECUTIONS_A_PLEINE_CHARGE.into();
            } else {
                while executions == 0 || debut.elapsed() < occupe {
                    ecarts += self.comparer(bilan, 1)?;
                    executions += 1;
                }
                std::thread::sleep(PERIODE.saturating_sub(debut.elapsed()));
            }
            bilan.executions += executions;
            bilan.ecarts += ecarts;
            bilan.noter(rang, executions, ecarts, 0);
        }
        Ok(())
    }
}

/// Attend sans rien demander à la carte ; `false` s'il faut s'arrêter.
fn reposer(duree: Duration, continuer: &mut dyn FnMut() -> bool) -> bool {
    let depart = Instant::now();
    while depart.elapsed() < duree {
        if !continuer() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Enchaîne les cycles tant que `continuer` le dit. `bilan` garde ce qui a été fait si la carte lâche en route.
pub(crate) fn traverser(
    materiel: &Materiel,
    bilan: &mut BilanTransitions,
    blocs: u32,
    rythme: Rythme,
    fausser: bool,
    continuer: &mut dyn FnMut() -> bool,
) -> Resultat<()> {
    let mut banc = Banc {
        materiel,
        voie: Voie::nouvelle(materiel, D3D12_COMMAND_LIST_TYPE_DIRECT)?,
        zone: Zone::nouvelle(materiel, blocs)?,
        calcul: Calcul::nouveau(materiel)?,
    };
    bilan.octets = banc.zone.octets();

    // Étalonnage à pleine vitesse : des exécutions d'environ 1 ms, référence prise avec la longueur retenue.
    let reference = |banc: &mut Banc<'_>| -> Resultat<f64> {
        let depart = Instant::now();
        banc.calcul
            .executer(banc.materiel, &mut banc.voie, Genre::Reference, 1)?;
        Ok(depart.elapsed().as_secs_f64().max(1e-4))
    };
    reference(&mut banc)?;
    let secondes = reference(&mut banc)?;
    let voulues = f64::from(banc.calcul.iterations) * DUREE_VISEE.as_secs_f64() / secondes;
    // `as` borne un flottant à l'intervalle de l'entier, déjà serré ici.
    banc.calcul.iterations = voulues.clamp(64.0, f64::from(1_u32 << 20)) as u32;
    bilan.iterations = banc.calcul.iterations;
    reference(&mut banc)?;

    let mut cycle = 0_u32;
    while continuer() {
        let graine = graine(cycle);
        let fausser_ce_cycle = fausser && cycle == 0;
        banc.zone
            .remplir(materiel, &mut banc.voie, graine, false, fausser_ce_cycle)?;
        if fausser_ce_cycle {
            let mots = banc
                .calcul
                .executer(materiel, &mut banc.voie, Genre::Faussee, 1)?;
            bilan.ecarts += u64::from(mots.first().copied().unwrap_or(0));
            bilan.executions += 1;
        }
        if !reposer(rythme.repos, continuer) {
            break;
        }
        banc.relire(bilan, 0, graine)?;

        let mut complet = true;
        for (rang, (_, charge)) in (1..).zip(CHARGES) {
            if !continuer() {
                complet = false;
                break;
            }
            banc.rafales(bilan, rang, charge, rythme.phase, continuer)?;
            banc.relire(bilan, rang, graine)?;
        }
        if complet && continuer() {
            bilan.cycles += 1;
        }
        cycle += 1;
    }
    Ok(())
}
