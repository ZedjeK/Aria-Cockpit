//! Le calcul vérifié : la carte chauffe et tire sur sa limite de puissance, comme pendant l'inférence d'un LLM. Il
//! est déterministe : la première exécution sert de référence, chaque suivante doit donner exactement le même
//! résultat, sinon le cœur a fauté (décalage de fréquence ou undervolt trop poussés).

// Tout ce module enregistre des commandes Direct3D 12 : l'exception `unsafe` vaut pour lui entier.
#![allow(unsafe_code)]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

use crate::appareil::{Resultat, transition};
use crate::stabilite::materiel::{Compteurs, Materiel, Voie, adresse, apres_ecriture, cases};
use crate::stabilite::verdict::{FILS, MotFaux};

/// Groupes de 256 fils d'une exécution : un million de fils.
const GROUPES: u32 = 4096;
/// Durée visée d'une exécution : la carte reste occupée sans bloquer le pilote.
const DUREE_VISEE: Duration = Duration::from_millis(60);
const ITERATIONS_DE_DEPART: u32 = 2048;
const EXECUTIONS_PAR_ENVOI: u32 = 8;

/// Les tampons du calcul et la longueur retenue.
pub(crate) struct Calcul {
    resultats: ID3D12Resource,
    compteurs: Compteurs,
    pub(crate) iterations: u32,
}

/// Ce qu'une exécution doit faire.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Genre {
    /// Écrit le résultat qui servira de comparaison.
    Reference,
    /// Compare à la référence.
    Controle,
    /// Compare, avec une itération de plus : tous les résultats doivent différer.
    Faussee,
}

impl Calcul {
    pub(crate) fn nouveau(materiel: &Materiel) -> Resultat<Self> {
        Ok(Self {
            resultats: materiel.tampon(FILS * 4)?,
            compteurs: Compteurs::nouveaux(materiel)?,
            iterations: ITERATIONS_DE_DEPART,
        })
    }

    /// Enchaîne `nombre` exécutions et rend les compteurs : écarts, puis les premiers fils fautifs.
    pub(crate) fn executer(
        &self,
        materiel: &Materiel,
        voie: &mut Voie,
        genre: Genre,
        nombre: u32,
    ) -> Resultat<[u32; 64]> {
        let liste = voie.commencer(materiel)?;
        transition(
            &liste,
            &self.resultats,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        self.compteurs.brancher(&liste);
        let comparer = u32::from(genre != Genre::Reference);
        let iterations = self.iterations + u32::from(genre == Genre::Faussee);
        // L'ordre des constantes du shader ; seuls le mode et la longueur servent au calcul.
        let constantes: [u32; 8] = [0, 0, 0, comparer, 0, 0, iterations, 0];
        // SAFETY : la signature a un tampon en 0 et 8 constantes en 2 ; `constantes` vit pendant l'appel.
        unsafe {
            liste.SetPipelineState(&materiel.bruler);
            liste.SetComputeRootUnorderedAccessView(0, adresse(&self.resultats));
            liste.SetComputeRoot32BitConstants(2, 8, constantes.as_ptr().cast(), 0);
            for _ in 0..nombre {
                liste.Dispatch(GROUPES, 1, 1);
                apres_ecriture(&liste, &self.resultats);
            }
        }
        self.compteurs.rapatrier(&liste);
        voie.executer(materiel)?;
        self.compteurs.lire()
    }
}

/// Ce que le calcul vérifié a donné.
#[derive(Default)]
pub(crate) struct BilanCalcul {
    pub(crate) executions: u64,
    pub(crate) ecarts: u64,
    pub(crate) iterations: u32,
    /// Fils fautifs relevés : toujours les mêmes, la référence ou le code est en cause ; au hasard, la carte.
    pub(crate) fils: BTreeSet<u32>,
    pub(crate) premiers: Vec<MotFaux>,
}

/// Calcule et vérifie tant que `continuer` le dit. `bilan` garde ce qui a été fait si la carte lâche en route.
pub(crate) fn bruler(
    materiel: &Materiel,
    bilan: &mut BilanCalcul,
    fausser: bool,
    continuer: &mut dyn FnMut() -> bool,
) -> Resultat<()> {
    let mut voie = Voie::nouvelle(materiel, D3D12_COMMAND_LIST_TYPE_COMPUTE)?;
    let mut calcul = Calcul::nouveau(materiel)?;

    let depart = Instant::now();
    calcul.executer(materiel, &mut voie, Genre::Reference, 1)?;
    let secondes = depart.elapsed().as_secs_f64().max(1e-3);
    let voulues = f64::from(calcul.iterations) * DUREE_VISEE.as_secs_f64() / secondes;
    // `as` borne un flottant à l'intervalle de l'entier, déjà serré ici.
    calcul.iterations = voulues.clamp(256.0, f64::from(1_u32 << 20)) as u32;
    bilan.iterations = calcul.iterations;
    // La référence se reprend avec la longueur retenue.
    calcul.executer(materiel, &mut voie, Genre::Reference, 1)?;

    if fausser {
        let mots = calcul.executer(materiel, &mut voie, Genre::Faussee, 1)?;
        bilan.ecarts += u64::from(mots.first().copied().unwrap_or(0));
        bilan.executions += 1;
    }
    while continuer() {
        let mots = calcul.executer(materiel, &mut voie, Genre::Controle, EXECUTIONS_PAR_ENVOI)?;
        let ecarts = mots.first().copied().unwrap_or(0);
        bilan.ecarts += u64::from(ecarts);
        bilan.executions += u64::from(EXECUTIONS_PAR_ENVOI);
        for (fil, attendu, relu) in cases(&mots, ecarts) {
            bilan.fils.insert(fil);
            if bilan.premiers.len() < 16 {
                bilan.premiers.push(MotFaux::nouveau(fil.into(), attendu, relu));
            }
        }
    }
    Ok(())
}
