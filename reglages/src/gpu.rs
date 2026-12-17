//! Poser un réglage sur la carte graphique et le défaire. Tout réglage s'efface au redémarrage, sauf s'il est gardé
//! par la tâche de démarrage. Un refus du pilote ramène la carte à l'état d'avant. Les fichiers sont ceux de la 0.30,
//! dans un dossier que tout programme peut écrire : rien n'en sort sans être confronté aux plages de la carte.

use std::path::{Path, PathBuf};

use aria_pc::carte_gpu::{HORLOGE_COEUR, HORLOGE_MEMOIRE};
use aria_pc::reglage_gpu::{EtatGpu, Identite, Limites, ProfilNomme, ReglagePose, sans_le_profil};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::fichiers;
use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::sauvegarde::{self, Entree};
use crate::systeme::{Issue, Systeme};

pub const IDENTIFIANT: &str = "nvidia.gputuning";
const NOM: &str = "Réglage de la carte graphique";
const FICHIER: &str = "gpu-profile.json";
const PROFILS: &str = "profils.json";
const JOURNAL: &str = "gpu-profile.log";
const TAILLE_MAX: u64 = 1024 * 1024;
const PROFILS_MAX: usize = 100;

/// La carte et sa tâche de démarrage.
pub trait Gpu {
    fn identite(&self) -> Identite;
    fn limites(&self) -> Option<Limites>;
    fn puissance(&self) -> Option<u32>;
    fn decalage(&self, horloge: u32) -> Option<i32>;
    fn retirer_plafond(&self) -> Issue;
    fn poser_plafond(&self, min: u32, max: u32) -> Issue;
    fn poser_puissance(&self, milliwatts: u32) -> Issue;
    fn poser_decalage(&self, horloge: u32, mhz: i32) -> Issue;
    /// La tâche de démarrage existe-t-elle ?
    fn tache_existe(&self) -> bool;
    /// # Errors
    /// L'appli n'est pas installée : une tâche administrateur ne doit pas lancer un exe modifiable sans droits.
    fn tache_possible(&self) -> Issue;
    fn creer_la_tache(&self) -> Issue;
    fn supprimer_la_tache(&self) -> Issue;
    fn demarrage_de_windows(&self) -> OffsetDateTime;
    /// Confie tout l'envoi d'un réglage au processus élevé. `None` : cette carte-ci l'écrit elle-même.
    fn envoyer_confie(&self, _cible: &EtatGpu) -> Option<Issue> {
        None
    }
}

/// Ce que la carte portait avant la première écriture : puissance et décalages (un plafond ne se relit pas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Depart {
    pub puissance_mw: u32,
    pub decalage_coeur: i32,
    pub decalage_memoire: i32,
}

impl Depart {
    #[must_use]
    pub fn lire(gpu: &dyn Gpu) -> Option<Self> {
        Some(Self {
            puissance_mw: gpu.puissance()?,
            decalage_coeur: gpu.decalage(HORLOGE_COEUR).unwrap_or(0),
            decalage_memoire: gpu.decalage(HORLOGE_MEMOIRE).unwrap_or(0),
        })
    }
}

/// Côté processus élevé : envoie un réglage demandé par un processus sans droits. Il passe s'il est dans les bornes
/// d'Aria, ou s'il remet la puissance et les décalages que la carte portait avant la première écriture (posés par un
/// autre outil, par exemple), dans les plages du pilote.
///
/// # Errors
/// Valeur hors de ces bornes, ou refusée par le pilote.
pub fn envoyer_demande(gpu: &dyn Gpu, depart: Option<Depart>, cible: &EtatGpu) -> Issue {
    let limites = gpu.limites().ok_or("Les plages de la carte ne se lisent pas.")?;
    let retour_au_depart = depart.is_some_and(|d| {
        d.puissance_mw == cible.puissance_mw
            && d.decalage_coeur == cible.decalage_coeur
            && d.decalage_memoire == cible.decalage_memoire
    });
    if !retour_au_depart {
        limites.prudentes().permet(cible)?;
    }
    envoyer(gpu, cible)
}

/// Envoie le réglage à la carte : plafond retiré, décalages, puis plafond (calculé sur la courbe déjà décalée) et
/// puissance. Une valeur inchangée n'est pas réécrite, un réglage que la carte refuse n'est pas envoyé.
fn envoyer(gpu: &dyn Gpu, cible: &EtatGpu) -> Issue {
    if let Some(issue) = gpu.envoyer_confie(cible) {
        return issue;
    }
    let limites = gpu.limites().ok_or("Les plages de la carte ne se lisent pas.")?;
    limites.permet(cible)?;
    if limites.plafond_possible {
        gpu.retirer_plafond()?;
    }
    for (horloge, voulu, reglable) in [
        (
            HORLOGE_COEUR,
            cible.decalage_coeur,
            limites.decalage_coeur_possible(),
        ),
        (
            HORLOGE_MEMOIRE,
            cible.decalage_memoire,
            limites.decalage_memoire_possible(),
        ),
    ] {
        if reglable && gpu.decalage(horloge) != Some(voulu) {
            gpu.poser_decalage(horloge, voulu)?;
        }
    }
    if cible.plafond_mhz != 0 {
        gpu.poser_plafond(limites.frequence_min, cible.plafond_mhz)?;
    }
    if limites.puissance_reglable && gpu.puissance() != Some(cible.puissance_mw) {
        gpu.poser_puissance(cible.puissance_mw)?;
    }
    Ok(())
}

/// Le réglage d'une carte, avec le dossier de données où il se note.
pub struct Reglages<'a> {
    pub gpu: &'a dyn Gpu,
    pub donnees: &'a Path,
}

/// De quoi dater la sauvegarde et le journal.
#[derive(Clone, Copy)]
pub struct Moment<'a> {
    pub quand: OffsetDateTime,
    pub ordinateur: &'a str,
}

impl Reglages<'_> {
    fn noter(&self, quand: OffsetDateTime, texte: &str) {
        let le = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            quand.year(),
            u8::from(quand.month()),
            quand.day(),
            quand.hour(),
            quand.minute(),
            quand.second()
        );
        // Un journal qui ne s'écrit pas n'arrête pas un réglage.
        let _ = fichiers::ajouter(self.donnees, JOURNAL, &format!("{le} {texte}"));
    }

    fn limites(&self) -> Issue<Limites> {
        self.gpu
            .limites()
            .ok_or_else(|| "Les plages de la carte ne se lisent pas.".to_owned())
    }

    fn lire_le_fichier(&self) -> Option<ReglagePose> {
        let texte = fichiers::lire_borne(self.donnees, FICHIER, TAILLE_MAX).ok()?;
        serde_json::from_str(texte.trim_start_matches('\u{feff}')).ok()
    }

    fn effacer_le_fichier(&self) {
        let _ = fichiers::effacer(self.donnees, FICHIER);
    }

    /// Le réglage noté pour cette carte, tant qu'il tient : un essai non gardé disparaît au redémarrage.
    #[must_use]
    pub fn pose(&self) -> Option<ReglagePose> {
        let pose = self.lire_le_fichier()?;
        if pose.efface_par_redemarrage(self.gpu.demarrage_de_windows()) {
            self.effacer_le_fichier();
            return None;
        }
        (!pose.pour_une_autre_carte(&self.gpu.identite())).then_some(pose)
    }

    /// La carte est-elle réglée pour une autre (carte changée) ?
    #[must_use]
    pub fn autre_carte(&self) -> Option<String> {
        self.lire_le_fichier()
            .filter(|p| p.pour_une_autre_carte(&self.gpu.identite()))
            .map(|p| p.gpu_name)
    }

    /// L'état actuel. NVML ne relit pas un plafond de fréquence : c'est celui qu'Aria a noté.
    ///
    /// # Errors
    /// La puissance ou un décalage réglable est illisible.
    pub fn lire(&self) -> Issue<EtatGpu> {
        let limites = self.limites()?;
        let decalage = |horloge, reglable: bool| match self.gpu.decalage(horloge) {
            Some(v) => Ok(v),
            None if reglable => Err("Décalage de fréquence illisible.".to_owned()),
            None => Ok(0),
        };
        Ok(EtatGpu {
            puissance_mw: self.gpu.puissance().ok_or("Limite de puissance illisible.")?,
            plafond_mhz: self.pose().and_then(|p| p.actuel()).map_or(0, |e| e.plafond_mhz),
            decalage_coeur: decalage(HORLOGE_COEUR, limites.decalage_coeur_possible())?,
            decalage_memoire: decalage(HORLOGE_MEMOIRE, limites.decalage_memoire_possible())?,
            au_demarrage: self.gpu.tache_existe(),
        })
    }

    /// Les valeurs d'usine, si Aria a posé un réglage sur cette carte.
    #[must_use]
    pub fn origine(&self) -> Option<EtatGpu> {
        let notee = EtatGpu::depuis_brut(&self.pose()?.origin)?;
        Some(self.gpu.limites()?.usine(notee.puissance_mw))
    }

    /// Pose un réglage : sauvegarde des valeurs d'avant à la première fois, retour à elles au moindre refus, tâche de
    /// démarrage créée ou supprimée selon le choix.
    ///
    /// # Errors
    /// Valeur hors plage, sauvegarde impossible, refus du pilote ou de la tâche.
    pub fn appliquer(&self, moment: Moment<'_>, cible: &EtatGpu, sauvegarder: bool) -> Issue {
        if self.autre_carte().is_some() {
            self.oublier(moment.quand)?;
        }
        self.limites()?.permet(cible)?;
        if cible.au_demarrage {
            self.gpu.tache_possible()?;
        }
        let avant = self.lire()?;
        let pose = self.pose();
        let origine = self.limites()?.usine(avant.puissance_mw);
        if pose.is_none() && sauvegarder {
            let entree = Entree {
                id: IDENTIFIANT.to_owned(),
                display_name: NOM.to_owned(),
                category: Categorie::Nvidia,
                raw: avant.brut(),
                display: avant.decrire(),
            };
            sauvegarde::enregistrer(
                &self.donnees.join("Sauvegardes"),
                moment.quand,
                moment.ordinateur,
                "Avant réglage GPU",
                vec![entree],
            )
            .map_err(|e| format!("Sauvegarde impossible ({e}) : rien n'a été appliqué."))?;
        }
        if let Err(refus) = envoyer(self.gpu, cible) {
            self.noter(
                moment.quand,
                &format!(
                    "Refusé par le pilote : {} ({refus}) ; retour à {}",
                    cible.decrire(),
                    avant.decrire()
                ),
            );
            // Sans gravité si cela échoue aussi : le redémarrage remettra l'origine.
            let _ = envoyer(self.gpu, &avant);
            return Err(refus);
        }
        self.noter(
            moment.quand,
            &format!("Appliqué : {} (avant : {})", cible.decrire(), avant.decrire()),
        );
        if cible.au_demarrage {
            self.gpu.creer_la_tache()?;
        } else {
            self.gpu.supprimer_la_tache()?;
        }
        if cible.meme_reglage(&origine) && !cible.au_demarrage {
            self.effacer_le_fichier();
            return Ok(());
        }
        let identite = self.gpu.identite();
        let note = ReglagePose {
            origin: origine.brut(),
            current: cible.brut(),
            applied_at: moment.quand.format(&Rfc3339).map_err(|e| e.to_string())?,
            gpu_uuid: identite.uuid,
            gpu_name: identite.nom,
        };
        let texte = serde_json::to_string_pretty(&note).map_err(|e| e.to_string())?;
        fichiers::reecrire(self.donnees, FICHIER, texte.as_bytes()).map(|_| ())
    }

    /// Remet les valeurs d'usine et supprime la tâche.
    ///
    /// # Errors
    /// Refus du pilote ou de la tâche.
    pub fn revenir_d_origine(&self, moment: Moment<'_>) -> Issue {
        if self.autre_carte().is_some() {
            return self.oublier(moment.quand);
        }
        match self.origine() {
            Some(origine) => self.appliquer(moment, &origine, false),
            None => self.gpu.supprimer_la_tache(),
        }
    }

    /// Oublie le réglage noté et sa tâche, sans toucher à la carte.
    ///
    /// # Errors
    /// La tâche ne se supprime pas.
    pub fn oublier(&self, quand: OffsetDateTime) -> Issue {
        self.gpu.supprimer_la_tache()?;
        self.effacer_le_fichier();
        self.noter(quand, "Réglage enregistré oublié : rien n'a été appliqué.");
        Ok(())
    }

    /// À l'ouverture de session : repose le réglage gardé, s'il est pour cette carte et dans les bornes d'Aria (le
    /// fichier est modifiable sans droits, la tâche tourne en administrateur).
    ///
    /// # Errors
    /// Réglage hors bornes ou refusé.
    pub fn reappliquer(&self, quand: OffsetDateTime) -> Issue<String> {
        let resultat = self.reappliquer_sans_noter();
        match &resultat {
            Ok(texte) => self.noter(quand, texte),
            Err(e) => self.noter(quand, &format!("Échec : {e}")),
        }
        resultat
    }

    fn reappliquer_sans_noter(&self) -> Issue<String> {
        let Some(pose) = self.lire_le_fichier() else {
            return Ok("Aucun réglage à réappliquer.".to_owned());
        };
        let Some(etat) = pose.actuel().filter(|e| e.au_demarrage) else {
            return Ok("Aucun réglage à réappliquer.".to_owned());
        };
        if pose.pour_une_autre_carte(&self.gpu.identite()) {
            return Ok(format!(
                "Carte changée : réglage de « {} » non réappliqué. Ouvre la page Réglage GPU.",
                pose.gpu_name
            ));
        }
        self.limites()?.prudentes().permet(&etat)?;
        envoyer(self.gpu, &etat)?;
        Ok(format!("Réappliqué : {}", etat.decrire()))
    }

    fn tous_les_profils(&self) -> Vec<ProfilNomme> {
        fichiers::lire_borne(self.donnees, PROFILS, TAILLE_MAX)
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    fn ecrire_les_profils(&self, profils: &[ProfilNomme]) -> Issue {
        let texte = serde_json::to_string_pretty(profils).map_err(|e| e.to_string())?;
        fichiers::reecrire(self.donnees, PROFILS, texte.as_bytes()).map(|_| ())
    }

    /// Les profils de cette carte, le plus récent d'abord.
    #[must_use]
    pub fn profils(&self) -> Vec<ProfilNomme> {
        let identite = self.gpu.identite();
        let mut profils = self.tous_les_profils();
        profils.retain(|p| p.va_avec(&identite) && EtatGpu::depuis_brut(&p.state).is_some());
        profils.sort_by(|a, b| b.at.cmp(&a.at));
        profils
    }

    /// Enregistre un réglage sous un nom ; un profil de même nom pour cette carte est remplacé.
    ///
    /// # Errors
    /// Nom vide ou trop long, trop de profils, ou écriture impossible.
    pub fn enregistrer_profil(&self, quand: OffsetDateTime, nom: &str, etat: &EtatGpu, note: &str) -> Issue {
        let nom = nom.trim();
        if nom.is_empty() || nom.chars().count() > 60 || nom.chars().any(char::is_control) {
            return Err("Donne un nom de 1 à 60 caractères.".to_owned());
        }
        let identite = self.gpu.identite();
        let mut profils = sans_le_profil(self.tous_les_profils(), nom, &identite);
        if profils.len() >= PROFILS_MAX {
            return Err("Trop de profils : supprimes-en avant d'en ajouter.".to_owned());
        }
        profils.push(ProfilNomme {
            name: nom.to_owned(),
            state: etat.brut(),
            at: quand.format(&Rfc3339).map_err(|e| e.to_string())?,
            gpu_uuid: identite.uuid,
            gpu_name: identite.nom,
            driver_version: identite.pilote,
            note: note.chars().take(200).collect(),
        });
        self.ecrire_les_profils(&profils)
    }

    /// # Errors
    /// Écriture impossible.
    pub fn supprimer_profil(&self, nom: &str) -> Issue {
        let restants = sans_le_profil(self.tous_les_profils(), nom, &self.gpu.identite());
        self.ecrire_les_profils(&restants)
    }
}

/// La ligne qui permet à « Restauration » de remettre l'état d'avant le réglage GPU. Elle ne s'affiche pas dans
/// « Optimisation » : la carte se règle dans sa page.
struct DansLaRestauration {
    fiche: Fiche,
    donnees: PathBuf,
}

impl DansLaRestauration {
    fn avec<T>(&self, systeme: &dyn Systeme, agir: impl FnOnce(&Reglages<'_>) -> Issue<T>) -> Issue<T> {
        let gpu = systeme
            .gpu()
            .ok_or("Carte NVIDIA inaccessible (pilote ou NVML absent).")?;
        agir(&Reglages {
            gpu: gpu.as_ref(),
            donnees: &self.donnees,
        })
    }
}

impl Reglage for DansLaRestauration {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        Some("Se règle dans la page Réglage GPU".to_owned())
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let etat = self.avec(systeme, |r| r.lire())?;
        Ok(Valeur::nouvelle(etat.brut(), etat.decrire()))
    }

    fn cible(&self, systeme: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: self.lire(systeme)?,
            motif: "Réglé dans la page Réglage GPU".to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        EtatGpu::depuis_brut(brut).map(|e| e.decrire())
    }

    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        EtatGpu::depuis_brut(actuelle)
            .zip(EtatGpu::depuis_brut(cible))
            .is_some_and(|(a, c)| a == c)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let cible = EtatGpu::depuis_brut(brut).ok_or_else(|| format!("Réglage GPU illisible : {brut}"))?;
        let moment = Moment {
            quand: aria_pc::diagnostic::maintenant(),
            ordinateur: "",
        };
        self.avec(systeme, |r| r.appliquer(moment, &cible, false))
    }
}

pub(crate) fn reglage(donnees: &Path) -> Box<dyn Reglage> {
    let mut fiche = Fiche::nouvelle(IDENTIFIANT, NOM, Categorie::Nvidia);
    fiche.coche = false;
    fiche.cache_si_sans_objet = true;
    Box::new(DansLaRestauration {
        fiche,
        donnees: donnees.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::faux::{Faux, FauxGpu};

    const MOMENT: Moment<'static> = Moment {
        quand: datetime!(2026-12-10 21:30:05 +01:00),
        ordinateur: "PC",
    };

    fn voulu() -> EtatGpu {
        EtatGpu {
            puissance_mw: 272_000,
            plafond_mhz: 2550,
            decalage_coeur: 150,
            decalage_memoire: 500,
            au_demarrage: false,
        }
    }

    #[test]
    fn appliquer_sauvegarde_ordonne_et_revenir_d_origine_efface() {
        let dossier = tempfile::tempdir().unwrap();
        let faux = Faux::default();
        let gpu = FauxGpu::sur(&faux);
        let reglages = Reglages {
            gpu: &gpu,
            donnees: dossier.path(),
        };
        reglages.appliquer(MOMENT, &voulu(), true).unwrap();
        assert_eq!(
            faux.etat().gpu_ordres,
            [
                "retirer le plafond",
                "décalage 0 = 150",
                "décalage 2 = 500",
                "plafond 210-2550",
                "puissance 272000"
            ]
        );
        assert_eq!(reglages.lire().unwrap(), voulu());
        assert_eq!(reglages.origine().map(|o| o.puissance_mw), Some(320_000));
        assert_eq!(sauvegarde::lister(&dossier.path().join("Sauvegardes")).len(), 1);

        reglages.revenir_d_origine(MOMENT).unwrap();
        assert_eq!(reglages.lire().unwrap(), gpu.limites().unwrap().usine(0));
        assert!(reglages.pose().is_none());
    }

    #[test]
    fn un_refus_du_pilote_ramene_a_l_etat_d_avant_et_rien_n_est_note() {
        let dossier = tempfile::tempdir().unwrap();
        let faux = Faux::default();
        faux.etat().gpu_refuse_la_puissance = true;
        let gpu = FauxGpu::sur(&faux);
        let reglages = Reglages {
            gpu: &gpu,
            donnees: dossier.path(),
        };
        assert!(reglages.appliquer(MOMENT, &voulu(), true).is_err());
        let apres = reglages.lire().unwrap();
        assert_eq!(
            (apres.decalage_coeur, apres.decalage_memoire, apres.plafond_mhz),
            (0, 0, 0)
        );
        assert!(reglages.pose().is_none());
        let journal = std::fs::read_to_string(dossier.path().join("gpu-profile.log")).unwrap();
        assert!(journal.contains("Refusé par le pilote"));
    }

    #[test]
    fn une_valeur_hors_plage_ou_un_demarrage_impossible_n_envoient_rien() {
        let dossier = tempfile::tempdir().unwrap();
        let faux = Faux::default();
        faux.etat().gpu_tache_impossible = true;
        let gpu = FauxGpu::sur(&faux);
        let reglages = Reglages {
            gpu: &gpu,
            donnees: dossier.path(),
        };
        let trop = EtatGpu {
            decalage_coeur: 5000,
            ..voulu()
        };
        assert!(reglages.appliquer(MOMENT, &trop, true).is_err());
        let garde = EtatGpu {
            au_demarrage: true,
            ..voulu()
        };
        assert!(reglages.appliquer(MOMENT, &garde, true).is_err());
        assert!(faux.etat().gpu_ordres.is_empty());
    }

    #[test]
    fn au_demarrage_seul_un_reglage_prudent_de_cette_carte_se_repose() {
        let dossier = tempfile::tempdir().unwrap();
        let faux = Faux::default();
        let gpu = FauxGpu::sur(&faux);
        let reglages = Reglages {
            gpu: &gpu,
            donnees: dossier.path(),
        };
        let ecrire = |courant: &str, carte: &str| {
            let note = ReglagePose {
                current: courant.to_owned(),
                gpu_uuid: carte.to_owned(),
                ..ReglagePose::default()
            };
            fichiers::reecrire(dossier.path(), FICHIER, &serde_json::to_vec(&note).unwrap()).unwrap();
        };
        // Un fichier trafiqué ne pousse pas la carte au-delà des bornes d'Aria.
        ecrire("p=272000;o=900;b=1", "GPU-essai");
        assert!(reglages.reappliquer(MOMENT.quand).is_err());
        ecrire("p=272000;o=100;b=1", "GPU-autre");
        assert!(
            reglages
                .reappliquer(MOMENT.quand)
                .unwrap()
                .starts_with("Carte changée")
        );
        assert!(faux.etat().gpu_ordres.is_empty());
        ecrire("p=272000;o=100;b=1", "GPU-essai");
        assert!(
            reglages
                .reappliquer(MOMENT.quand)
                .unwrap()
                .starts_with("Réappliqué")
        );
    }

    #[test]
    fn un_profil_s_enregistre_se_remplace_et_se_supprime() {
        let dossier = tempfile::tempdir().unwrap();
        let faux = Faux::default();
        let gpu = FauxGpu::sur(&faux);
        let reglages = Reglages {
            gpu: &gpu,
            donnees: dossier.path(),
        };
        reglages
            .enregistrer_profil(MOMENT.quand, "Calme", &voulu(), "Réglage manuel")
            .unwrap();
        reglages
            .enregistrer_profil(MOMENT.quand, " calme ", &voulu(), "Réglage manuel")
            .unwrap();
        assert_eq!(reglages.profils().len(), 1);
        assert!(
            reglages
                .enregistrer_profil(MOMENT.quand, "  ", &voulu(), "Réglage manuel")
                .is_err()
        );
        reglages.supprimer_profil("CALME").unwrap();
        assert!(reglages.profils().is_empty());
    }

    #[test]
    fn une_demande_hors_des_bornes_d_aria_ne_passe_que_pour_revenir_au_depart() {
        let faux = Faux::default();
        let carte = FauxGpu::sur(&faux);
        let hors = EtatGpu {
            puissance_mw: 320_000,
            decalage_coeur: 1000,
            ..EtatGpu::default()
        };
        let autre_depart = Depart {
            puissance_mw: 320_000,
            decalage_coeur: 0,
            decalage_memoire: 0,
        };
        assert!(envoyer_demande(&carte, None, &hors).is_err());
        assert!(envoyer_demande(&carte, Some(autre_depart), &hors).is_err());
        assert!(faux.etat().gpu_ordres.is_empty());
        let meme_depart = Depart {
            decalage_coeur: 1000,
            ..autre_depart
        };
        assert_eq!(envoyer_demande(&carte, Some(meme_depart), &hors), Ok(()));
    }
}
