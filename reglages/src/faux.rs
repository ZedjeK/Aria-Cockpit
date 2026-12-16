//! Un Windows imité, pour essayer les réglages sans rien changer au PC.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use aria_pc::charge::{Fabricant, LimiteDeCharge};
use aria_pc::pilote::{Couleurs, EtatVrr, Plage, Politique, ValeurPilote};
use aria_pc::reglage_gpu::{Identite, Limites};
use time::OffsetDateTime;
use time::macros::datetime;

use crate::gpu::Gpu;
use crate::systeme::{Confie, Donnee, Issue, Ruche, Systeme};

type Cle = (u8, String, String);

#[derive(Default)]
pub(crate) struct Etat {
    pub(crate) registre: BTreeMap<Cle, Donnee>,
    pub(crate) ruches_refusees: BTreeSet<u8>,
    pub(crate) plan: String,
    pub(crate) plans_absents: BTreeSet<String>,
    pub(crate) etat_minimal: u32,
    pub(crate) mode: String,
    pub(crate) sur_batterie: bool,
    pub(crate) souris: [i32; 3],
    pub(crate) animations: bool,
    pub(crate) frequences: BTreeMap<String, u32>,
    pub(crate) hibernation: Option<u64>,
    pub(crate) services: Vec<String>,
    pub(crate) paquets_retires: Vec<String>,
    pub(crate) store: Vec<String>,
    pub(crate) recall: bool,
    pub(crate) charge: Option<LimiteDeCharge>,
    pub(crate) bios: Vec<String>,
    pub(crate) pilote: BTreeMap<u32, u32>,
    pub(crate) vrr: Option<EtatVrr>,
    pub(crate) couleurs: Option<Couleurs>,
    pub(crate) gpu_ordres: Vec<String>,
    pub(crate) gpu_decalages: BTreeMap<u32, i32>,
    pub(crate) gpu_puissance: Option<u32>,
    pub(crate) gpu_tache: bool,
    pub(crate) gpu_tache_impossible: bool,
    pub(crate) gpu_refuse_la_puissance: bool,
    /// Comme l'interface sans droits : `Some(true)` confie et réussit, `Some(false)` l'accord est refusé.
    pub(crate) accord: Option<bool>,
    pub(crate) confies: Vec<(String, String)>,
}

#[derive(Default)]
pub(crate) struct Faux(Arc<Mutex<Etat>>);

/// La carte graphique du Windows imité.
pub(crate) struct FauxGpu(Faux);

impl FauxGpu {
    pub(crate) fn sur(faux: &Faux) -> Self {
        Self(Faux(Arc::clone(&faux.0)))
    }

    fn ordre(&self, texte: String) -> Issue {
        self.0.etat().gpu_ordres.push(texte);
        Ok(())
    }
}

impl Gpu for FauxGpu {
    fn identite(&self) -> Identite {
        Identite {
            nom: "RTX d'essai".to_owned(),
            uuid: "GPU-essai".to_owned(),
            pilote: "1.0".to_owned(),
        }
    }

    fn limites(&self) -> Option<Limites> {
        Some(Limites {
            puissance_min_mw: 150_000,
            puissance_max_mw: 400_000,
            puissance_usine_mw: 320_000,
            frequence_min: 210,
            frequence_max: 3105,
            coeur_min: -1000,
            coeur_max: 1000,
            memoire_min: -2000,
            memoire_max: 6000,
            plafond_possible: true,
            puissance_reglable: true,
        })
    }

    fn puissance(&self) -> Option<u32> {
        Some(self.0.etat().gpu_puissance.unwrap_or(320_000))
    }

    fn decalage(&self, horloge: u32) -> Option<i32> {
        Some(self.0.etat().gpu_decalages.get(&horloge).copied().unwrap_or(0))
    }

    fn retirer_plafond(&self) -> Issue {
        self.ordre("retirer le plafond".to_owned())
    }

    fn poser_plafond(&self, min: u32, max: u32) -> Issue {
        self.ordre(format!("plafond {min}-{max}"))
    }

    fn poser_puissance(&self, milliwatts: u32) -> Issue {
        if self.0.etat().gpu_refuse_la_puissance {
            return Err("Limite de puissance : il faut les droits administrateur.".to_owned());
        }
        self.0.etat().gpu_puissance = Some(milliwatts);
        self.ordre(format!("puissance {milliwatts}"))
    }

    fn poser_decalage(&self, horloge: u32, mhz: i32) -> Issue {
        self.0.etat().gpu_decalages.insert(horloge, mhz);
        self.ordre(format!("décalage {horloge} = {mhz}"))
    }

    fn tache_existe(&self) -> bool {
        self.0.etat().gpu_tache
    }

    fn tache_possible(&self) -> Issue {
        if self.0.etat().gpu_tache_impossible {
            Err("L'appli n'est pas installée.".to_owned())
        } else {
            Ok(())
        }
    }

    fn creer_la_tache(&self) -> Issue {
        self.tache_possible()?;
        self.0.etat().gpu_tache = true;
        Ok(())
    }

    fn supprimer_la_tache(&self) -> Issue {
        self.0.etat().gpu_tache = false;
        Ok(())
    }

    fn demarrage_de_windows(&self) -> OffsetDateTime {
        datetime!(2026-12-10 08:00:00 +01:00)
    }
}

fn rang(ruche: Ruche) -> u8 {
    match ruche {
        Ruche::Utilisateur => 0,
        Ruche::Machine => 1,
    }
}

fn cle(ruche: Ruche, chemin: &str, nom: &str) -> Cle {
    (rang(ruche), chemin.to_ascii_lowercase(), nom.to_ascii_lowercase())
}

impl Faux {
    pub(crate) fn etat(&self) -> std::sync::MutexGuard<'_, Etat> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn poser(&self, ruche: Ruche, chemin: &str, nom: &str, valeur: Donnee) {
        self.etat().registre.insert(cle(ruche, chemin, nom), valeur);
    }

    pub(crate) fn valeur(&self, ruche: Ruche, chemin: &str, nom: &str) -> Option<Donnee> {
        self.etat().registre.get(&cle(ruche, chemin, nom)).cloned()
    }

    pub(crate) fn refuser(&self, ruche: Ruche) {
        self.etat().ruches_refusees.insert(rang(ruche));
    }

    fn permis(&self, ruche: Ruche) -> Issue {
        if self.etat().ruches_refusees.contains(&rang(ruche)) {
            Err("Accès refusé.".to_owned())
        } else {
            Ok(())
        }
    }
}

impl Systeme for Faux {
    fn lire(&self, ruche: Ruche, chemin: &str, nom: &str) -> Option<Donnee> {
        self.valeur(ruche, chemin, nom)
    }

    fn cle_existe(&self, ruche: Ruche, chemin: &str) -> bool {
        let chemin = chemin.to_ascii_lowercase();
        let sous = format!("{chemin}\\");
        self.etat()
            .registre
            .keys()
            .any(|(r, c, _)| *r == rang(ruche) && (*c == chemin || c.starts_with(&sous)))
    }

    fn sous_cles(&self, ruche: Ruche, chemin: &str) -> Vec<String> {
        let sous = format!("{}\\", chemin.to_ascii_lowercase());
        let noms: BTreeSet<String> = self
            .etat()
            .registre
            .keys()
            .filter(|(r, _, _)| *r == rang(ruche))
            .filter_map(|(_, c, _)| c.strip_prefix(&sous))
            .filter_map(|reste| reste.split('\\').next().map(str::to_owned))
            .collect();
        noms.into_iter().collect()
    }

    fn ecrire(&self, ruche: Ruche, chemin: &str, nom: &str, valeur: &Donnee) -> Issue {
        self.permis(ruche)?;
        self.poser(ruche, chemin, nom, valeur.clone());
        Ok(())
    }

    fn effacer(&self, ruche: Ruche, chemin: &str, nom: &str) -> Issue {
        self.permis(ruche)?;
        self.etat().registre.remove(&cle(ruche, chemin, nom));
        Ok(())
    }

    fn plan_actif(&self) -> Issue<String> {
        Ok(self.etat().plan.clone())
    }

    fn activer_plan(&self, plan: &str) -> Issue {
        self.etat().plan = plan.to_owned();
        Ok(())
    }

    fn plan_existe(&self, plan: &str) -> bool {
        !self.etat().plans_absents.contains(plan)
    }

    fn etat_minimal(&self, _: &str) -> Issue<u32> {
        Ok(self.etat().etat_minimal)
    }

    fn regler_etat_minimal(&self, _: &str, pourcent: u32) -> Issue {
        self.etat().etat_minimal = pourcent;
        Ok(())
    }

    fn mode_alimentation(&self) -> Issue<String> {
        Ok(self.etat().mode.clone())
    }

    fn regler_mode_alimentation(&self, mode: &str) -> Issue {
        self.etat().mode = mode.to_owned();
        Ok(())
    }

    fn sur_secteur(&self) -> bool {
        !self.etat().sur_batterie
    }

    fn souris(&self) -> Issue<[i32; 3]> {
        Ok(self.etat().souris)
    }

    fn regler_souris(&self, valeurs: [i32; 3]) -> Issue {
        self.etat().souris = valeurs;
        Ok(())
    }

    fn animations(&self) -> Issue<bool> {
        Ok(self.etat().animations)
    }

    fn regler_animations(&self, actives: bool) -> Issue {
        self.etat().animations = actives;
        Ok(())
    }

    fn frequence(&self, sortie: &str) -> Issue<u32> {
        self.etat()
            .frequences
            .get(sortie)
            .copied()
            .ok_or_else(|| "Écran introuvable.".to_owned())
    }

    fn regler_frequence(&self, sortie: &str, hertz: u32) -> Issue {
        self.etat().frequences.insert(sortie.to_owned(), hertz);
        Ok(())
    }

    fn fichier_hibernation(&self) -> Option<u64> {
        self.etat().hibernation
    }

    fn regler_hibernation(&self, active: bool) -> Issue {
        self.etat().hibernation = active.then_some(8 << 30);
        Ok(())
    }

    fn confier(&self, _: &str, valeurs: &[(String, String)]) -> Option<Issue<Confie>> {
        let accord = self.etat().accord?;
        if !accord {
            return Some(Err("refusé dans la fenêtre de Windows".to_owned()));
        }
        self.etat().confies.extend_from_slice(valeurs);
        Some(Ok(Confie {
            point_cree: true,
            point_message: "Point créé.".to_owned(),
            issues: valeurs.iter().map(|_| Ok(())).collect(),
        }))
    }

    fn commande_service(&self, arguments: &[&str]) -> Issue {
        self.etat().services.push(arguments.join(" "));
        // « config <nom> start= <mode> » : le registre suit, comme sous Windows.
        if let ["config", nom, "start=", mode] = arguments {
            let chemin = format!(r"SYSTEM\CurrentControlSet\Services\{nom}");
            let demarrage = match *mode {
                "disabled" => 4,
                "demand" => 3,
                _ => 2,
            };
            self.poser(Ruche::Machine, &chemin, "Start", Donnee::Mot(demarrage));
            let differe = u32::from(*mode == "delayed-auto");
            self.poser(Ruche::Machine, &chemin, "DelayedAutostart", Donnee::Mot(differe));
        }
        Ok(())
    }

    fn retirer_paquet(&self, nom_complet: &str) -> Issue {
        let mut etat = self.etat();
        etat.paquets_retires.push(nom_complet.to_owned());
        let fin = nom_complet.to_ascii_lowercase();
        etat.registre.retain(|(_, c, _), _| !c.ends_with(&fin));
        Ok(())
    }

    fn ouvrir_le_store(&self, requete: &str) -> Issue {
        self.etat().store.push(requete.to_owned());
        Ok(())
    }

    fn recall_present(&self) -> bool {
        self.etat().recall
    }

    fn limite_de_charge(&self, _: Fabricant) -> Option<LimiteDeCharge> {
        self.etat().charge.clone()
    }

    fn ecrire_bios_dell(&self, attribut: &str, valeur: &str) -> Issue {
        self.etat().bios.push(format!("{attribut}={valeur}"));
        Ok(())
    }

    fn ecrire_bios_hp(&self, valeur: &str) -> Issue {
        self.etat().bios.push(valeur.to_owned());
        Ok(())
    }

    fn pilote_lire(&self, identifiant: u32) -> Issue<ValeurPilote> {
        let valeur = self.etat().pilote.get(&identifiant).copied();
        Ok(ValeurPilote {
            valeur,
            choisie: valeur.is_some(),
        })
    }

    fn pilote_ecrire(&self, identifiant: u32, valeur: u32) -> Issue {
        self.etat().pilote.insert(identifiant, valeur);
        Ok(())
    }

    fn pilote_retablir(&self, identifiant: u32) -> Issue {
        self.etat().pilote.remove(&identifiant);
        Ok(())
    }

    fn vrr(&self, _: &str) -> Option<EtatVrr> {
        self.etat().vrr
    }

    fn couleurs(&self, _: &str) -> Issue<Couleurs> {
        self.etat()
            .couleurs
            .ok_or_else(|| "Couleurs illisibles".to_owned())
    }

    fn regler_couleurs(&self, _: &str, politique: Politique, plage: Plage) -> Issue {
        self.etat().couleurs = Some(Couleurs {
            politique,
            plage,
            rgb: true,
        });
        Ok(())
    }

    fn gpu(&self) -> Option<Box<dyn Gpu>> {
        Some(Box::new(FauxGpu::sur(self)))
    }

    fn point_de_restauration(&self, description: &str) -> (bool, String) {
        (true, description.to_owned())
    }
}
