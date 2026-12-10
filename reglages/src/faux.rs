//! Un Windows imité, pour essayer les réglages sans rien changer au PC.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use aria_pc::charge::{Fabricant, LimiteDeCharge};
use aria_pc::pilote::{Couleurs, EtatVrr, Plage, Politique, ValeurPilote};

use crate::systeme::{Donnee, Issue, Ruche, Systeme};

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
}

#[derive(Default)]
pub(crate) struct Faux(Mutex<Etat>);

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

    fn point_de_restauration(&self, description: &str) -> (bool, String) {
        (true, description.to_owned())
    }
}
