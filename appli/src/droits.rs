//! Ce que Cockpit fait avec les droits administrateur (décision 0018 du socle). L'interface, sans droits, garde toute
//! la logique : sauvegardes, fichiers, journal. Elle confie au processus élevé les seules écritures qui exigent les
//! droits, et celui-ci ne croit rien de ce qu'il reçoit : réglages de son catalogue, valeurs reconnues, bornes de la
//! carte. Aucune opération ne reçoit de chemin, de commande ni de clé de registre.

use std::path::Path;
use std::sync::OnceLock;

use aria_coeur::canal::{ARGUMENT_PROCESSUS, Client, OperationPermanente};
use aria_coeur::demarrage::nom_valeur;
use aria_coeur::demarrage::tache::windows as tache;
use aria_coeur::fenetre::droits::{demander_eleve, interroger_eleve};
use aria_pc::charge::{Fabricant, LimiteDeCharge};
use aria_pc::pilote::{Couleurs, EtatVrr, Plage, Politique, ValeurPilote};
use aria_pc::reglage_gpu::{EtatGpu, Identite, Limites};
use aria_reglages::catalogue::catalogue;
use aria_reglages::gpu::{Depart, Gpu, envoyer_demande};
use aria_reglages::session::poser_confies;
use aria_reglages::systeme::{Confie, Donnee, Issue, Ruche, Systeme};
use aria_reglages::windows_gpu::{CarteReelle, exe_installe, retirer_les_taches, tache_presente};
use aria_reglages::windows_reel::{Windows, servir_le_compte};
use aria_reglages::windows_tache_0_30 as ancienne;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::AppHandle;
use time::OffsetDateTime;

use crate::{mises_a_jour, nettoyage, travaux, ventilation};

/// Les opérations du processus élevé, et rien d'autre.
pub(crate) const OPERATIONS: &[(&str, OperationPermanente)] = &[
    (REGLAGES, poser_les_reglages),
    (POINT, creer_le_point),
    (CARTE, regler_la_carte),
    (TACHE, regler_la_tache),
    (BIOS, redemarrer_sur_le_bios),
    (DEMARRAGE, reprendre_le_demarrage),
    (LIMITE_0_30, desactiver_la_limite_0_30),
    (LIMITE, lire_la_limite),
    (mises_a_jour::MAJ_WINDOWS, mises_a_jour::installer_windows),
    (mises_a_jour::MAJ_APPLIS, mises_a_jour::installer_applis),
    (nettoyage::NETTOYAGE, nettoyage::nettoyer_windows),
    (travaux::SUIVRE, travaux::suivre),
    (travaux::ANNULER, travaux::annuler),
    (ventilation::DEMARRER, ventilation::demarrer_eleve),
    (ventilation::SUIVRE, ventilation::suivre_eleve),
    (ventilation::ARRETER, ventilation::arreter_eleve),
    (ventilation::RENDRE, ventilation::rendre_eleve),
];

/// Joué par le processus élevé quand l'interface ferme ou disparaît : ventilateurs rendus, travail arrêté.
pub(crate) fn a_l_arret() {
    ventilation::arreter_la_tenue();
    travaux::arreter();
}

const REGLAGES: &str = "reglages";
const POINT: &str = "point-de-restauration";
const CARTE: &str = "carte-reglage";
const TACHE: &str = "carte-tache";
pub(crate) const BIOS: &str = "bios";
pub(crate) const DEMARRAGE: &str = "demarrage-0-30";
pub(crate) const LIMITE_0_30: &str = "limite-0-30";
const LIMITE: &str = "limite-de-charge";

/// Le plus de réglages qu'une demande peut porter, et la longueur de chacun.
const VALEURS_MAX: usize = 500;
const TEXTE_MAX: usize = 400;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemandeDeReglages {
    point: String,
    valeurs: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemandeDeCarte {
    cible: EtatGpu,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemandeDeTache {
    creer: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DemandeDeDemarrage {
    pub demarrer: bool,
}

fn lire_la_demande<T: DeserializeOwned>(donnees: &Value) -> Result<T, String> {
    T::deserialize(donnees).map_err(|_| "Demande illisible.".to_owned())
}

/// Le nom d'un point de restauration : court, et toujours au nom de l'appli.
fn nom_de_point(point: &str) -> Result<&str, String> {
    let admis = point.starts_with("Aria Cockpit - ")
        && point.chars().count() <= 60
        && !point.chars().any(char::is_control);
    admis
        .then_some(point)
        .ok_or_else(|| "Demande refusée.".to_owned())
}

fn verifier(demande: &DemandeDeReglages) -> Result<(), String> {
    nom_de_point(&demande.point)?;
    let trop = demande.valeurs.len() > VALEURS_MAX
        || demande
            .valeurs
            .iter()
            .any(|(id, brut)| id.len() > TEXTE_MAX || brut.len() > TEXTE_MAX);
    if trop {
        Err("Demande refusée.".to_owned())
    } else {
        Ok(())
    }
}

// ─── Côté processus élevé ────────────────────────────────────────────────────────────────────────────────────────

fn poser_les_reglages(client: &Client, donnees: &Value) -> Result<Value, String> {
    let demande: DemandeDeReglages = lire_la_demande(donnees)?;
    verifier(&demande)?;
    servir_le_compte(&client.sid);
    // Le catalogue est reconstruit ici, sur ce que ce processus lit du PC : rien n'en vient de l'interface.
    let profil = aria_pc::inventaire::collecter()?;
    // Le dossier de données ne sert qu'à restaurer la carte graphique, qui ne passe pas par cette opération.
    let reglages = catalogue(&profil, &Windows, Path::new(""));
    let confie = poser_confies(&reglages, &Windows, &demande.point, &demande.valeurs);
    serde_json::to_value(confie).map_err(|e| e.to_string())
}

fn creer_le_point(_: &Client, donnees: &Value) -> Result<Value, String> {
    let point: String = lire_la_demande(donnees)?;
    Ok(json!(Windows.point_de_restauration(nom_de_point(&point)?)))
}

/// La carte telle que ce processus l'a trouvée avant sa première écriture.
static DEPART: OnceLock<Option<Depart>> = OnceLock::new();

fn carte() -> Result<CarteReelle, String> {
    CarteReelle::ouvrir().ok_or_else(|| "Carte NVIDIA inaccessible (pilote ou NVML absent).".to_owned())
}

fn regler_la_carte(_: &Client, donnees: &Value) -> Result<Value, String> {
    let demande: DemandeDeCarte = lire_la_demande(donnees)?;
    let carte = carte()?;
    let depart = *DEPART.get_or_init(|| Depart::lire(&carte));
    envoyer_demande(&carte, depart, &demande.cible).map(|()| Value::Null)
}

/// Une tâche s'ouvre avec la session du compte qui la crée : celui de l'interface, ou rien.
fn du_meme_compte(client: &Client) -> Result<(), String> {
    let moi = aria_coeur::canal::windows::decrire(std::process::id()).map_err(|e| e.to_string())?;
    if moi.sid == client.sid {
        Ok(())
    } else {
        Err(
            "Démarrer avec Windows demande que ce soit ton compte qui donne l'accord administrateur."
                .to_owned(),
        )
    }
}

fn regler_la_tache(client: &Client, donnees: &Value) -> Result<Value, String> {
    let demande: DemandeDeTache = lire_la_demande(donnees)?;
    if demande.creer {
        du_meme_compte(client)?;
        carte()?.creer_la_tache()?;
    } else {
        // Sans carte : la tâche se retire aussi après un changement de carte, ou à la désinstallation.
        retirer_les_taches()?;
    }
    Ok(Value::Null)
}

/// Remplace la tâche « Démarrer avec Windows » de la 0.30. Rien sans elle : cette opération ne sert qu'une fois, et ne
/// pose pas de tâche élevée sur un PC qui n'en avait pas.
fn reprendre_le_demarrage(client: &Client, donnees: &Value) -> Result<Value, String> {
    let demande: DemandeDeDemarrage = lire_la_demande(donnees)?;
    if !ancienne::existe() {
        return Err("La tâche de la 0.30 n'est plus là : rien à reprendre.".to_owned());
    }
    // Avant de poser la nouvelle : une tâche du même nom qui lance autre chose n'est pas la nôtre à remplacer.
    ancienne::controler()?;
    // La nouvelle d'abord : si elle est refusée, l'ancienne reste.
    if demande.demarrer {
        du_meme_compte(client)?;
        let exe = exe_installe()?;
        let reserve = exe.parent().ok_or("Le dossier de l'appli est introuvable.")?;
        let arguments = format!("{ARGUMENT_PROCESSUS} {}", client.sid);
        tache::inscrire(nom_valeur(), &exe, reserve, &arguments).map_err(|e| e.to_string())?;
    }
    ancienne::retirer().map(|()| Value::Null)
}

/// Désactive la tâche « Limite de charge » de la 0.30, qui relancerait l'ancien exe avec les droits. Rien n'est reçu.
fn desactiver_la_limite_0_30(_: &Client, donnees: &Value) -> Result<Value, String> {
    lire_la_demande::<()>(donnees)?;
    ancienne::desactiver_la_limite().map(|()| Value::Null)
}

fn redemarrer_sur_le_bios(_: &Client, _: &Value) -> Result<Value, String> {
    let programme = aria_pc::inventaire::system32()
        .map(|d| d.join("shutdown.exe"))
        .ok_or("Le dossier de Windows est introuvable.")?;
    let sortie = std::process::Command::new(programme)
        .args(["/r", "/fw", "/t", "10"])
        .output()
        .map_err(|e| format!("Redémarrage impossible : {e}"))?;
    if sortie.status.success() {
        Ok(Value::Null)
    } else {
        Err("Windows a refusé de redémarrer sur le BIOS.".to_owned())
    }
}

/// La limite de charge du BIOS, que Windows ne montre qu'aux administrateurs. Rien n'est reçu : les deux fabricants
/// connus sont essayés, et seul le bon répond.
fn lire_la_limite(_: &Client, donnees: &Value) -> Result<Value, String> {
    lire_la_demande::<()>(donnees)?;
    let limite = aria_pc::charge::lire(Fabricant::Dell).or_else(|| aria_pc::charge::lire(Fabricant::Hp));
    serde_json::to_value(limite).map_err(|e| e.to_string())
}

// ─── Côté interface ──────────────────────────────────────────────────────────────────────────────────────────────

/// Demande une opération au processus élevé, en le lançant au besoin (accord de Windows).
pub(crate) fn demander<T: DeserializeOwned>(
    app: &AppHandle,
    nom: &str,
    demande: &impl Serialize,
) -> Result<T, String> {
    let donnees = serde_json::to_value(demande).map_err(|e| e.to_string())?;
    let reponse = demander_eleve(app, nom, donnees)?;
    serde_json::from_value(reponse).map_err(|e| format!("Réponse illisible du processus élevé : {e}"))
}

/// Étape de la désinstallation : retire la tâche « Profil GPU » que l'appli a posée (page Réglage GPU, « Garder au
/// démarrage »). Rien n'est demandé à Windows quand elle n'existe pas, et l'étape se rejoue sans dommage.
pub(crate) fn retirer_la_tache_gpu(app: &AppHandle) -> Result<String, String> {
    etape_de_retrait(tache_presente(), || {
        demander::<()>(app, TACHE, &DemandeDeTache { creer: false })
    })
}

/// Le bilan de l'étape : `presente` dit si la tâche existe, `retirer` la retire (avec l'accord de Windows).
fn etape_de_retrait(presente: bool, retirer: impl FnOnce() -> Issue) -> Result<String, String> {
    if !presente {
        return Ok("aucune tâche « Profil GPU » à retirer".to_owned());
    }
    retirer()
        .map(|()| "tâche « Profil GPU » retirée".to_owned())
        .map_err(|e| format!("la tâche « Profil GPU » est restée : {e}"))
}

/// La limite de charge lue par le processus élevé, s'il tourne déjà : une lecture ne le lance jamais.
pub(crate) fn limite_elevee(app: &AppHandle) -> Result<Option<LimiteDeCharge>, String> {
    let reponse = interroger_eleve(app, LIMITE, Value::Null)?;
    serde_json::from_value(reponse).map_err(|e| format!("Réponse illisible du processus élevé : {e}"))
}

/// Lance au besoin le processus élevé (accord de Windows) pour qu'il puisse répondre à `limite_elevee`.
pub(crate) fn lancer_pour_la_limite(app: &AppHandle) -> Result<(), String> {
    demander::<Option<LimiteDeCharge>>(app, LIMITE, &()).map(|_| ())
}

/// Windows vu de l'interface : elle lit et écrit elle-même ce qui n'exige pas les droits, et confie le reste.
pub(crate) struct DeLInterface(AppHandle);

impl DeLInterface {
    pub(crate) fn nouveau(app: &AppHandle) -> Self {
        Self(app.clone())
    }
}

/// La carte vue de l'interface : elle la lit elle-même, et confie les écritures.
pub(crate) struct CarteConfiee {
    lecture: CarteReelle,
    app: AppHandle,
}

impl CarteConfiee {
    pub(crate) fn nouvelle(lecture: CarteReelle, app: &AppHandle) -> Self {
        Self {
            lecture,
            app: app.clone(),
        }
    }

    fn refus() -> Issue {
        Err("Cette écriture revient au processus élevé.".to_owned())
    }
}

impl Gpu for CarteConfiee {
    fn identite(&self) -> Identite {
        self.lecture.identite()
    }

    fn limites(&self) -> Option<Limites> {
        self.lecture.limites()
    }

    fn puissance(&self) -> Option<u32> {
        self.lecture.puissance()
    }

    fn decalage(&self, horloge: u32) -> Option<i32> {
        self.lecture.decalage(horloge)
    }

    // Jamais appelées : tout l'envoi est confié d'un bloc (`envoyer_confie`).
    fn retirer_plafond(&self) -> Issue {
        Self::refus()
    }

    fn poser_plafond(&self, _: u32, _: u32) -> Issue {
        Self::refus()
    }

    fn poser_puissance(&self, _: u32) -> Issue {
        Self::refus()
    }

    fn poser_decalage(&self, _: u32, _: i32) -> Issue {
        Self::refus()
    }

    fn envoyer_confie(&self, cible: &EtatGpu) -> Option<Issue> {
        Some(demander::<()>(
            &self.app,
            CARTE,
            &DemandeDeCarte { cible: *cible },
        ))
    }

    fn tache_existe(&self) -> bool {
        self.lecture.tache_existe()
    }

    fn tache_possible(&self) -> Issue {
        self.lecture.tache_possible()
    }

    fn creer_la_tache(&self) -> Issue {
        demander(&self.app, TACHE, &DemandeDeTache { creer: true })
    }

    fn supprimer_la_tache(&self) -> Issue {
        demander(&self.app, TACHE, &DemandeDeTache { creer: false })
    }

    fn demarrage_de_windows(&self) -> OffsetDateTime {
        self.lecture.demarrage_de_windows()
    }
}

impl Systeme for DeLInterface {
    fn confier(&self, point: &str, valeurs: &[(String, String)]) -> Option<Issue<Confie>> {
        let demande = DemandeDeReglages {
            point: point.to_owned(),
            valeurs: valeurs.to_vec(),
        };
        Some(demander(&self.0, REGLAGES, &demande))
    }

    fn point_de_restauration(&self, description: &str) -> (bool, String) {
        demander(&self.0, POINT, &description)
            .unwrap_or_else(|e| (false, format!("Point de restauration non créé : {e}")))
    }

    fn gpu(&self) -> Option<Box<dyn Gpu>> {
        let carte = CarteReelle::ouvrir()?;
        Some(Box::new(CarteConfiee::nouvelle(carte, &self.0)))
    }

    fn lire(&self, ruche: Ruche, cle: &str, nom: &str) -> Option<Donnee> {
        Windows.lire(ruche, cle, nom)
    }

    fn cle_existe(&self, ruche: Ruche, cle: &str) -> bool {
        Windows.cle_existe(ruche, cle)
    }

    fn sous_cles(&self, ruche: Ruche, cle: &str) -> Vec<String> {
        Windows.sous_cles(ruche, cle)
    }

    fn ecrire(&self, ruche: Ruche, cle: &str, nom: &str, valeur: &Donnee) -> Issue {
        Windows.ecrire(ruche, cle, nom, valeur)
    }

    fn effacer(&self, ruche: Ruche, cle: &str, nom: &str) -> Issue {
        Windows.effacer(ruche, cle, nom)
    }

    fn plan_actif(&self) -> Issue<String> {
        Windows.plan_actif()
    }

    fn activer_plan(&self, plan: &str) -> Issue {
        Windows.activer_plan(plan)
    }

    fn plan_existe(&self, plan: &str) -> bool {
        Windows.plan_existe(plan)
    }

    fn etat_minimal(&self, plan: &str) -> Issue<u32> {
        Windows.etat_minimal(plan)
    }

    fn regler_etat_minimal(&self, plan: &str, pourcent: u32) -> Issue {
        Windows.regler_etat_minimal(plan, pourcent)
    }

    fn mode_alimentation(&self) -> Issue<String> {
        Windows.mode_alimentation()
    }

    fn regler_mode_alimentation(&self, mode: &str) -> Issue {
        Windows.regler_mode_alimentation(mode)
    }

    fn sur_secteur(&self) -> bool {
        Windows.sur_secteur()
    }

    fn souris(&self) -> Issue<[i32; 3]> {
        Windows.souris()
    }

    fn regler_souris(&self, valeurs: [i32; 3]) -> Issue {
        Windows.regler_souris(valeurs)
    }

    fn animations(&self) -> Issue<bool> {
        Windows.animations()
    }

    fn regler_animations(&self, actives: bool) -> Issue {
        Windows.regler_animations(actives)
    }

    fn frequence(&self, sortie: &str) -> Issue<u32> {
        Windows.frequence(sortie)
    }

    fn regler_frequence(&self, sortie: &str, hertz: u32) -> Issue {
        Windows.regler_frequence(sortie, hertz)
    }

    fn fichier_hibernation(&self) -> Option<u64> {
        Windows.fichier_hibernation()
    }

    fn regler_hibernation(&self, active: bool) -> Issue {
        Windows.regler_hibernation(active)
    }

    fn commande_service(&self, arguments: &[&str]) -> Issue {
        Windows.commande_service(arguments)
    }

    fn retirer_paquet(&self, nom_complet: &str) -> Issue {
        Windows.retirer_paquet(nom_complet)
    }

    fn ouvrir_le_store(&self, requete: &str) -> Issue {
        Windows.ouvrir_le_store(requete)
    }

    fn recall_present(&self) -> bool {
        Windows.recall_present()
    }

    fn limite_de_charge(&self, fabricant: Fabricant) -> Option<LimiteDeCharge> {
        Windows.limite_de_charge(fabricant).or_else(|| {
            limite_elevee(&self.0)
                .ok()
                .flatten()
                .filter(|limite| limite.fabricant == fabricant)
        })
    }

    fn ecrire_bios_dell(&self, attribut: &str, valeur: &str) -> Issue {
        Windows.ecrire_bios_dell(attribut, valeur)
    }

    fn ecrire_bios_hp(&self, valeur: &str) -> Issue {
        Windows.ecrire_bios_hp(valeur)
    }

    fn pilote_lire(&self, identifiant: u32) -> Issue<ValeurPilote> {
        Windows.pilote_lire(identifiant)
    }

    fn pilote_ecrire(&self, identifiant: u32, valeur: u32) -> Issue {
        Windows.pilote_ecrire(identifiant, valeur)
    }

    fn pilote_retablir(&self, identifiant: u32) -> Issue {
        Windows.pilote_retablir(identifiant)
    }

    fn vrr(&self, sortie: &str) -> Option<EtatVrr> {
        Windows.vrr(sortie)
    }

    fn couleurs(&self, sortie: &str) -> Issue<Couleurs> {
        Windows.couleurs(sortie)
    }

    fn regler_couleurs(&self, sortie: &str, politique: Politique, plage: Plage) -> Issue {
        Windows.regler_couleurs(sortie, politique, plage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Client {
        Client {
            sid: "S-1-5-21-1-2-3-1001".to_owned(),
        }
    }

    #[test]
    fn sans_tache_la_desinstallation_ne_demande_rien_a_windows() {
        let mut demandee = false;
        let bilan = etape_de_retrait(false, || {
            demandee = true;
            Ok(())
        });
        assert!(!demandee, "Windows n'a rien à retirer : aucune demande");
        assert_eq!(bilan.as_deref(), Ok("aucune tâche « Profil GPU » à retirer"));
    }

    #[test]
    fn la_tache_presente_est_retiree_et_le_bilan_le_dit() {
        let bilan = etape_de_retrait(true, || Ok(()));
        assert_eq!(bilan.as_deref(), Ok("tâche « Profil GPU » retirée"));
    }

    #[test]
    fn un_refus_de_windows_dit_que_la_tache_est_restee() {
        let bilan = etape_de_retrait(true, || Err("accès refusé".to_owned()));
        let message = bilan.unwrap_err();
        assert!(
            message.contains("est restée") && message.contains("accès refusé"),
            "{message}"
        );
    }

    #[test]
    fn la_suppression_de_la_tache_ne_demande_pas_de_carte() {
        // Une demande « creer : false » ne lit ni carte NVIDIA ni compte : sa forme reste la même, et rien d'autre n'est admis.
        assert!(lire_la_demande::<DemandeDeTache>(&json!({ "creer": false })).is_ok());
        assert!(lire_la_demande::<DemandeDeTache>(&json!({ "creer": false, "nom": "autre" })).is_err());
    }

    #[test]
    fn les_noms_des_operations_sont_admis_par_le_socle() {
        for (nom, _) in OPERATIONS {
            assert!(aria_coeur::droits::nom_valide(nom), "{nom}");
            assert!(!nom.starts_with("socle-"), "{nom}");
        }
    }

    #[test]
    fn un_point_de_restauration_porte_toujours_le_nom_de_l_appli() {
        assert!(nom_de_point("Aria Cockpit - Avant optimisation").is_ok());
        for refuse in [
            "Point d'un autre",
            "Aria Cockpit - \n",
            &format!("Aria Cockpit - {}", "x".repeat(60)),
        ] {
            assert!(nom_de_point(refuse).is_err(), "{refuse:?}");
        }
    }

    // Les refus qui suivent tombent avant toute lecture du PC et toute écriture.
    #[test]
    fn une_demande_mal_formee_est_refusee_sans_rien_faire() {
        let trop = vec![("a".to_owned(), "1".to_owned()); VALEURS_MAX + 1];
        for donnees in [
            json!(null),
            json!({ "point": "Aria Cockpit - x", "valeurs": [], "chemin": "C:\\" }),
            json!({ "point": "autre", "valeurs": [] }),
            json!({ "point": "Aria Cockpit - x", "valeurs": trop }),
        ] {
            assert!(poser_les_reglages(&client(), &donnees).is_err(), "{donnees}");
        }
        assert!(creer_le_point(&client(), &json!("autre")).is_err());
        assert!(lire_la_limite(&client(), &json!({ "fabricant": "Dell" })).is_err());
        assert!(regler_la_carte(&client(), &json!({ "cible": 12 })).is_err());
        assert!(regler_la_tache(&client(), &json!({ "creer": "oui" })).is_err());
        assert!(reprendre_le_demarrage(&client(), &json!({ "demarrer": true, "exe": "x" })).is_err());
        assert!(desactiver_la_limite_0_30(&client(), &json!({ "tache": "autre" })).is_err());
    }
}
