//! Les ventilateurs de la carte NVIDIA par NVML (fonctions officielles, cartes Maxwell et plus récentes, droits
//! administrateur). Imposer une vitesse passe les ventilateurs en manuel : le pilote ne suit plus la température, c'est
//! alors à la boucle de la courbe de le faire, puis de rendre la main. Un redémarrage ou un rechargement du pilote rend
//! aussi la main au pilote.

// Tout ce module appelle NVML : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le rend sûr.
#![allow(unsafe_code)]

use aria_pc::carte_gpu::{Appareil, Carte};

use crate::ventilation::boucle::Ventilateurs;

/// `NVML_FAN_POLICY_MANUAL`.
const POLITIQUE_MANUELLE: u32 = 1;

/// Ce qu'une carte sait faire de ses ventilateurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capacites {
    pub ventilateurs: u32,
    /// La plage que le pilote accepte, en % : en dessous, seul le pilote peut arrêter les ventilateurs.
    pub min: u32,
    pub max: u32,
}

pub struct VraisVentilateurs {
    carte: Carte,
    pub capacites: Capacites,
}

type ParVentilateur = unsafe extern "C" fn(Appareil, u32, *mut u32) -> i32;
type Imposer = unsafe extern "C" fn(Appareil, u32, u32) -> i32;
type Rendre = unsafe extern "C" fn(Appareil, u32) -> i32;

fn controler(statut: i32, quoi: &str) -> Result<(), String> {
    match statut {
        0 => Ok(()),
        2 => Err(format!("{quoi} : valeur refusée par le pilote.")),
        3 => Err(format!(
            "{quoi} : non pris en charge par ce pilote ou cette carte."
        )),
        4 => Err(format!("{quoi} : il faut les droits administrateur.")),
        autre => Err(format!("{quoi} : erreur NVML {autre}.")),
    }
}

impl VraisVentilateurs {
    /// Les ventilateurs de la première carte NVIDIA.
    ///
    /// # Errors
    /// Pas de pilote NVIDIA, pas de ventilateur pilotable, ou un pilote trop ancien.
    pub fn ouvrir() -> Result<Self, String> {
        let carte = Carte::ouvrir().ok_or("Aucune carte NVIDIA : il faut son pilote installé.")?;
        // Toutes les fonctions de pilotage sont indispensables : sans l'une d'elles, pas de courbe.
        let pilotables = [
            c"nvmlDeviceGetTemperature",
            c"nvmlDeviceGetFanSpeed_v2",
            c"nvmlDeviceSetFanSpeed_v2",
            c"nvmlDeviceSetDefaultFanSpeed_v2",
        ]
        .iter()
        // SAFETY : on ne fait que chercher l'adresse ; le type n'est pas utilisé.
        .all(|nom| unsafe { carte.nvml.fonction::<usize>(nom) }.is_some());
        if !pilotables {
            return Err("Le pilote NVIDIA de ce PC ne sait pas régler les ventilateurs.".to_owned());
        }
        let ventilateurs = carte
            .entier(c"nvmlDeviceGetNumFans")
            .filter(|n| *n > 0)
            .ok_or("Les ventilateurs de cette carte ne sont pas pilotables.")?;
        let (min, max) = carte
            .paire(c"nvmlDeviceGetMinMaxFanSpeed")
            .filter(|(bas, haut)| haut > bas && *haut <= 100)
            .unwrap_or((0, 100));
        Ok(Self {
            carte,
            capacites: Capacites {
                ventilateurs,
                min,
                max,
            },
        })
    }

    /// Un ventilateur est-il resté en manuel, laissé par un autre outil (ou par Aria, après un arrêt brutal) ?
    #[must_use]
    pub fn en_manuel(&self) -> bool {
        // SAFETY : nvmlDeviceGetFanControlPolicy_v2(appareil, ventilateur, *mut politique).
        let Some(politique): Option<ParVentilateur> =
            (unsafe { self.carte.nvml.fonction(c"nvmlDeviceGetFanControlPolicy_v2") })
        else {
            return false;
        };
        (0..self.capacites.ventilateurs).any(|ventilateur| {
            let mut valeur = 0_u32;
            // SAFETY : appareil valide, entier local.
            let lu = unsafe { politique(self.carte.appareil, ventilateur, &raw mut valeur) } == 0;
            lu && valeur == POLITIQUE_MANUELLE
        })
    }
}

impl Ventilateurs for VraisVentilateurs {
    fn temperature(&mut self) -> Option<u32> {
        self.carte.temperature()
    }

    fn imposer(&mut self, vitesse: u32) -> Result<(), String> {
        // SAFETY : nvmlDeviceSetFanSpeed_v2(appareil, ventilateur, vitesse).
        let poser: Imposer = unsafe { self.carte.nvml.fonction(c"nvmlDeviceSetFanSpeed_v2") }
            .ok_or("Ventilateurs : fonction absente de ce pilote.")?;
        let vitesse = vitesse.clamp(self.capacites.min, self.capacites.max);
        for ventilateur in 0..self.capacites.ventilateurs {
            // SAFETY : appareil valide.
            controler(
                unsafe { poser(self.carte.appareil, ventilateur, vitesse) },
                &format!("Ventilateur {}", ventilateur + 1),
            )?;
        }
        Ok(())
    }

    fn rendre(&mut self) -> Result<(), String> {
        // SAFETY : nvmlDeviceSetDefaultFanSpeed_v2(appareil, ventilateur).
        let rendre: Rendre = unsafe { self.carte.nvml.fonction(c"nvmlDeviceSetDefaultFanSpeed_v2") }
            .ok_or("Ventilateurs : fonction absente de ce pilote.")?;
        let mut premiere = None;
        for ventilateur in 0..self.capacites.ventilateurs {
            // SAFETY : appareil valide. Tous les ventilateurs sont essayés, même si l'un refuse.
            if let Err(e) = controler(
                unsafe { rendre(self.carte.appareil, ventilateur) },
                &format!("Ventilateur {}", ventilateur + 1),
            ) {
                premiere.get_or_insert(e);
            }
        }
        match premiere {
            None => Ok(()),
            Some(e) => Err(format!("Retour au mode automatique impossible. {e}")),
        }
    }
}
