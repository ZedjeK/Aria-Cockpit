//! « Mises à jour » : le pilote NVIDIA comparé au dernier Game Ready, et le BIOS. Aucune requête ne part avant que la
//! personne la demande ; rien n'est installé ici.

use std::time::Duration;

use aria_coeur::canal::Client;
use aria_coeur::fenetre::{Etat, taches};
use aria_coeur::http;
use aria_coeur::journal;
use aria_coeur::liens;
use aria_pc::diagnostic::bios::Guide;
use aria_pc::game_ready::{self, Pilote};
use aria_pc::windows_update::{self, Historique, MiseAJour};
use aria_reglages::systeme::Systeme;
use aria_reglages::windows_reel::Windows;
use aria_reglages::windows_update_installation::{self, Resultat};
use aria_reglages::winget;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::travaux::{self, mener};

const TABLE_DISTANTE: &str = "https://raw.githubusercontent.com/ZenitH-AT/nvidia-data/main/gpu-data.json";
const RECHERCHE: &str = "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup";
/// Le service du site de NVIDIA refuse les clients qui ne se présentent pas comme un navigateur.
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Aria";
const DELAI_DE_LA_TABLE: Duration = Duration::from_secs(8);
const DELAI_DU_SERVICE: Duration = Duration::from_secs(20);
/// Les hôtes d'où les liens s'ouvrent dans le navigateur (docs/FICHE.md, « Connexions sortantes »).
pub const HOTES_DES_LIENS: &[&str] = &[
    "www.google.com",
    "www.nvidia.com",
    "us.download.nvidia.com",
    "uk.download.nvidia.com",
    "support.microsoft.com",
    "go.microsoft.com",
    "learn.microsoft.com",
];

/// Le pilote installé et le dernier Game Ready.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VuePilote {
    pub carte: String,
    pub installe: Option<String>,
    pub dernier: Option<Pilote>,
    pub plus_recent: bool,
    /// Pourquoi la vérification n'a pas abouti.
    pub erreur: Option<String>,
}

/// Le BIOS de la carte mère : Aria ne sait pas s'il en existe un plus récent.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueBios {
    pub version: String,
    pub detail: String,
    /// Une recherche chez le fabricant, à ouvrir dans le navigateur.
    pub recherche: String,
}

/// Le BIOS, d'après l'inventaire déjà fait. Lecture seule, sans connexion.
fn bios_de(profil: &aria_pc::profil::Profil, guide: &Guide) -> VueBios {
    let carte = &profil.carte_mere;
    let marque = if guide.est_generique() {
        carte.fabricant.clone()
    } else {
        guide.marque.nom.clone()
    };
    let version = match carte.bios_date {
        Some(d) => format!(
            "BIOS {} du {:02}/{:02}/{}",
            carte.bios_version,
            d.day(),
            u8::from(d.month()),
            d.year()
        ),
        None => format!("BIOS {}", carte.bios_version),
    };
    let outil = if guide.est_generique() {
        "l'outil de mise à jour du fabricant".to_owned()
    } else {
        guide.marque.update_tool.clone()
    };
    let requete = format!("{marque} {} BIOS support", carte.produit);
    VueBios {
        version,
        detail: format!(
            "{marque} {}. Aria ne peut pas savoir s'il existe une version plus récente : compare sur la page support du \
             fabricant, puis mets à jour avec {outil}.",
            carte.produit
        ),
        recherche: format!("https://www.google.com/search?q={}", encoder(&requete)),
    }
}

/// Un texte pour une adresse web : tout ce qui n'est pas lettre, chiffre ou `-._~` est codé.
fn encoder(texte: &str) -> String {
    texte
        .bytes()
        .map(|o| match o {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(o).to_string(),
            autre => format!("%{autre:02X}"),
        })
        .collect()
}

/// La table des modèles : la plus récente si elle répond, sinon celle de l'appli.
fn table_des_modeles() -> serde_json::Value {
    let client: http::ureq::Agent = {
        let configuration = http::configuration()
            .user_agent(AGENT)
            .timeout_global(Some(DELAI_DE_LA_TABLE));
        configuration.build().into()
    };
    client
        .get(TABLE_DISTANTE)
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().read_to_string().ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .or_else(|| serde_json::from_str(game_ready::TABLE_EMBARQUEE).ok())
        .unwrap_or_default()
}

/// Interroge le service de NVIDIA pour cette carte.
fn chercher_le_dernier(carte: &str, portable: bool, build_windows: u32) -> Result<Pilote, String> {
    let nom = game_ready::normaliser(carte);
    let table = table_des_modeles();
    let pfid = game_ready::identifiant_de_modele(&table, &nom, portable).ok_or(
        "Modèle absent de la table des cartes NVIDIA (carte très récente ?) : vérifie avec l'application NVIDIA.",
    )?;
    // 135 : Windows 11, 57 : Windows 10 64 bits (identifiants du site NVIDIA).
    let systeme = if build_windows >= 22_000 { 135 } else { 57 };
    let adresse =
        format!("{RECHERCHE}&pfid={pfid}&osID={systeme}&dch=1&numberOfResults=10&languageCode=1078");
    let client: http::ureq::Agent = http::configuration()
        .user_agent(AGENT)
        .timeout_global(Some(DELAI_DU_SERVICE))
        .build()
        .into();
    let reponse = client
        .get(&adresse)
        .call()
        .map_err(
            |_| "Site NVIDIA injoignable : vérifie la connexion internet (ou le pare-feu de l'entreprise).",
        )?
        .body_mut()
        .read_to_string()
        .map_err(|_| "Réponse du site NVIDIA illisible : réessaie plus tard.")?;
    game_ready::dernier_game_ready(&reponse).ok_or_else(|| {
        "Le site NVIDIA n'a renvoyé aucun pilote lisible pour cette carte : le service a peut-être changé. Vérifie avec \
         l'application NVIDIA."
            .to_owned()
    })
}

/// Le pilote installé face au dernier Game Ready. Une connexion vers `gfwsl.geforce.com`, et vers GitHub pour la table.
#[tauri::command(async)]
pub fn verifier_le_pilote_nvidia(app: AppHandle, etat: State<'_, Etat>) -> Result<Option<VuePilote>, String> {
    let analyse = crate::mon_pc::analyse(&app, &etat, false)?;
    let profil = &analyse.profil;
    let Some(carte) = profil.carte_nvidia() else {
        return Ok(None);
    };
    let installe = carte.pilote_constructeur.clone();
    let mut vue = VuePilote {
        carte: carte.nom.clone(),
        installe: installe.clone(),
        dernier: None,
        plus_recent: false,
        erreur: None,
    };
    let cherche = taches::suivre(&app, "Vérification du pilote NVIDIA", |tache| {
        tache.en_grand();
        tache.lecture_seule();
        tache.sans_annulation();
        tache.avancer(None, "interrogation du site de NVIDIA");
        chercher_le_dernier(&carte.nom, profil.portable(), profil.systeme.build)
    });
    match cherche {
        Ok(dernier) => {
            vue.plus_recent = installe
                .as_deref()
                .is_some_and(|i| game_ready::est_plus_recent(&dernier.version, i));
            // Seules des adresses que le socle accepte d'ouvrir sont proposées : le service du site peut donner un autre
            // serveur de téléchargement un jour, et alors seule la page de détails reste.
            let ouvrable = |u: &str| liens::verifier_adresse(u, HOTES_DES_LIENS).is_ok();
            vue.dernier = Some(Pilote {
                details: dernier.details.filter(|u| ouvrable(u)),
                telechargement: if ouvrable(&dernier.telechargement) {
                    dernier.telechargement
                } else {
                    String::new()
                },
                ..dernier
            });
        }
        Err(e) => vue.erreur = Some(e),
    }
    let ligne = match (&vue.dernier, &vue.erreur) {
        (Some(d), _) => format!(
            "pilote {} installé, dernier Game Ready {}{}",
            installe.as_deref().unwrap_or("inconnu"),
            d.version,
            if vue.plus_recent { " (plus récent)" } else { "" }
        ),
        (None, Some(e)) => format!("pilote non vérifié : {e}"),
        (None, None) => "pilote non vérifié".to_owned(),
    };
    journal::consigner(&etat.dossier, "mises à jour", &ligne);
    Ok(Some(vue))
}

/// Le BIOS de la carte mère et de quoi chercher sa mise à jour. Lecture seule, sans connexion.
#[tauri::command(async)]
pub fn situer_le_bios(app: AppHandle, etat: State<'_, Etat>) -> Result<VueBios, String> {
    let analyse = crate::mon_pc::analyse(&app, &etat, false)?;
    let mut avis = Vec::new();
    let guide = Guide::pour(&analyse.profil.carte_mere.fabricant, &mut avis);
    Ok(bios_de(&analyse.profil, &guide))
}

// ─── Windows Update ──────────────────────────────────────────────────────────────────────────────────────────────

/// Le plus de mises à jour qu'une demande peut porter.
const MISES_MAX: usize = 200;
/// Les opérations de l'historique que la page montre.
const HISTORIQUE_MAX: usize = 40;

/// Une adresse n'est montrée que si le socle accepte de l'ouvrir : les liens de Microsoft viennent de Windows Update.
fn ouvrable(adresse: Option<String>) -> Option<String> {
    adresse.filter(|u| liens::verifier_adresse(u, HOTES_DES_LIENS).is_ok())
}

/// Ce que Windows Update propose. Une recherche de 10 à 60 secondes, qui part vers les serveurs de Microsoft : à la demande.
#[tauri::command(async)]
pub fn chercher_les_mises_a_jour_windows(
    app: AppHandle,
    etat: State<'_, Etat>,
) -> Result<Vec<MiseAJour>, String> {
    let tache = taches::commencer(&app, "Recherche des mises à jour Windows");
    tache.en_grand();
    tache.lecture_seule();
    tache.sans_annulation();
    tache.avancer(None, "interrogation de Windows Update");
    let issue = windows_update::chercher();
    let ligne = match &issue {
        Ok(mises) => format!("Windows Update : {} mise(s) à jour proposée(s)", mises.len()),
        Err(e) => format!("Windows Update : recherche impossible : {e}"),
    };
    journal::consigner(&etat.dossier, "mises à jour", &ligne);
    tache.finir(issue.as_ref().map(|_| ligne.clone()).map_err(Clone::clone));
    issue.map(|mises| {
        mises
            .into_iter()
            .map(|m| MiseAJour {
                lien: ouvrable(m.lien),
                ..m
            })
            .collect()
    })
}

/// L'historique de Windows Update, ce que Windows a fait seul en arrière-plan compris. Lecture seule.
#[tauri::command(async)]
pub fn historique_de_windows_update() -> Result<Historique, String> {
    windows_update::lire_l_historique(HISTORIQUE_MAX).map(|h| Historique {
        operations: h
            .operations
            .into_iter()
            .map(|o| windows_update::Operation {
                lien: ouvrable(o.lien),
                ..o
            })
            .collect(),
        ..h
    })
}

/// Ce que la page montre après l'installation.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanWindowsUpdate {
    pub resultats: Vec<Resultat>,
    /// Le point de restauration créé avant, ou la raison pour laquelle il ne l'a pas été.
    pub point_de_restauration: String,
    pub point_cree: bool,
    pub redemarrage: bool,
}

/// Installe les mises à jour cochées, après un point de restauration : une mise à jour ne se désinstalle pas depuis
/// Aria, le point est le filet de sécurité.
#[tauri::command(async)]
pub fn installer_les_mises_a_jour_windows(
    app: AppHandle,
    etat: State<'_, Etat>,
    cles: Vec<String>,
) -> Result<BilanWindowsUpdate, String> {
    crate::assistant::libre()?;
    cles_admises(&cles)?;
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let tache = taches::commencer(&app, "Mises à jour Windows");
    tache.en_grand();
    let issue = mener::<FaitWindows>(
        &app,
        MAJ_WINDOWS,
        &DemandeDeMises { choisies: cles },
        &mut |fait, texte| tache.avancer(fait, texte),
        &|| tache.annulee(),
    );
    let FaitWindows {
        point_cree,
        point,
        resultats,
    } = match issue {
        Ok(fait) => fait,
        Err(e) => {
            journal::consigner(
                &etat.dossier,
                "mises à jour",
                &format!("installation impossible : {e}"),
            );
            tache.finir(Err(e.clone()));
            return Err(e);
        }
    };
    journal::consigner(&etat.dossier, "restauration", &point);
    for r in &resultats {
        journal::consigner(&etat.dossier, "mises à jour", &ligne_windows(r));
    }
    let redemarrage = resultats.iter().any(|r| r.redemarrage);
    tache.finir(Ok(format!("{} mise(s) à jour traitée(s)", resultats.len())));
    Ok(BilanWindowsUpdate {
        resultats,
        point_de_restauration: point,
        point_cree,
        redemarrage,
    })
}

// ─── Applications (winget) ───────────────────────────────────────────────────────────────────────────────────────

/// Ce que winget propose de mettre à jour. Bloquant (jusqu'à 3 minutes) : à la demande, hors du fil de la fenêtre.
#[tauri::command(async)]
pub fn chercher_les_mises_a_jour_applis(
    app: AppHandle,
    etat: State<'_, Etat>,
) -> Result<winget::Recherche, String> {
    let tache = taches::commencer(&app, "Recherche des mises à jour d'applications");
    tache.en_grand();
    tache.lecture_seule();
    tache.sans_annulation();
    tache.avancer(None, "interrogation de winget");
    let issue = winget::chercher();
    let ligne = match &issue {
        Ok(r) => format!(
            "winget : {} mise(s) à jour proposée(s), {} ignorée(s)",
            r.paquets.len(),
            r.ignores.len()
        ),
        Err(e) => format!("winget : recherche impossible : {e}"),
    };
    journal::consigner(&etat.dossier, "mises à jour", &ligne);
    tache.finir(issue.as_ref().map(|_| ligne.clone()).map_err(Clone::clone));
    issue
}

/// Les notes de version de la nouvelle version d'une application, quand son paquet en donne. Une demande à winget.
#[tauri::command(async)]
pub fn notes_de_version_d_une_appli(id: String, source: Option<String>) -> winget::Notes {
    winget::notes(&id, source.as_deref())
}

/// Ce que la page montre après l'installation des applications.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanApplis {
    pub resultats: Vec<winget::Resultat>,
    pub point_de_restauration: String,
    pub point_cree: bool,
    pub redemarrage: bool,
}

/// Met à jour les applications cochées, une à la fois, après un point de restauration. Winget les retrouve par leur
/// identifiant à une nouvelle recherche : ce que la page envoie ne sert qu'à choisir.
#[tauri::command(async)]
pub fn installer_les_mises_a_jour_applis(
    app: AppHandle,
    etat: State<'_, Etat>,
    ids: Vec<String>,
) -> Result<BilanApplis, String> {
    crate::assistant::libre()?;
    ids_admis(&ids)?;
    let _seule = crate::optimisation::EN_COURS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let tache = taches::commencer(&app, "Mises à jour d'applications");
    tache.en_grand();
    let issue = mener::<FaitApplis>(
        &app,
        MAJ_APPLIS,
        &DemandeDeMises { choisies: ids },
        &mut |fait, texte| tache.avancer(fait, texte),
        &|| tache.annulee(),
    );
    let FaitApplis {
        point_cree,
        point,
        resultats,
    } = match issue {
        Ok(fait) => fait,
        Err(e) => {
            journal::consigner(
                &etat.dossier,
                "mises à jour",
                &format!("winget : installation impossible : {e}"),
            );
            tache.finir(Err(e.clone()));
            return Err(e);
        }
    };
    journal::consigner(&etat.dossier, "restauration", &point);
    for r in &resultats {
        journal::consigner(&etat.dossier, "mises à jour", &ligne_appli(r));
    }
    let redemarrage = resultats.iter().any(|r| r.redemarrage);
    tache.finir(Ok(format!("{} application(s) traitée(s)", resultats.len())));
    Ok(BilanApplis {
        resultats,
        point_de_restauration: point,
        point_cree,
        redemarrage,
    })
}

// ─── Lignes du journal ───────────────────────────────────────────────────────────────────────────────────────────

// Les mots sont ceux de la page (`STATUT` et `STATUT_APPLI` de `MisesAJour.svelte`) : le journal et elle disent pareil.

fn ligne_windows(r: &Resultat) -> String {
    use windows_update_installation::Statut;
    let statut = match r.statut {
        Statut::Installee => "installée",
        Statut::DejaAJour => "plus proposée par Windows (déjà installée ou remplacée)",
        Statut::Echec => "échec",
        Statut::Annulee => "annulée",
    };
    ligne(&r.titre, statut, r.erreur.as_deref())
}

fn ligne_appli(r: &winget::Resultat) -> String {
    use winget::Statut;
    let statut = match r.statut {
        Statut::Installee => "mise à jour",
        Statut::DejaAJour => "déjà à jour",
        Statut::Echec => "échec",
        Statut::Annulee => "annulée",
    };
    ligne(&r.nom, statut, r.erreur.as_deref())
}

fn ligne(nom: &str, statut: &str, erreur: Option<&str>) -> String {
    let detail = erreur.map_or(String::new(), |e| format!(" ({e})"));
    format!("{nom} : {statut}{detail}")
}

// ─── Côté processus élevé ────────────────────────────────────────────────────────────────────────────────────────

pub(crate) const MAJ_WINDOWS: &str = "maj-windows";
pub(crate) const MAJ_APPLIS: &str = "maj-applis";
const POINT_AVANT: &str = "Aria Cockpit - Avant mises à jour";

/// Les mises à jour cochées : des identifiants, que l'installation va rechercher de nouveau.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemandeDeMises {
    choisies: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct FaitWindows {
    point_cree: bool,
    point: String,
    resultats: Vec<windows_update_installation::Resultat>,
}

#[derive(Serialize, Deserialize)]
struct FaitApplis {
    point_cree: bool,
    point: String,
    resultats: Vec<winget::Resultat>,
}

/// Un identifiant de Windows Update est un GUID : rien d'autre n'a de raison de venir de la page.
fn cles_admises(cles: &[String]) -> Result<(), String> {
    if cles.is_empty() {
        return Err("Rien n'est coché.".to_owned());
    }
    let douteuse = |c: &String| c.len() > 64 || !c.chars().all(|x| x.is_ascii_hexdigit() || x == '-');
    if cles.len() > MISES_MAX || cles.iter().any(douteuse) {
        return Err("Demande refusée.".to_owned());
    }
    Ok(())
}

fn ids_admis(ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        return Err("Rien n'est coché.".to_owned());
    }
    if ids.len() > MISES_MAX || ids.iter().any(|i| !winget::argument_sur(i)) {
        return Err("Demande refusée.".to_owned());
    }
    Ok(())
}

fn demande_de_mises(donnees: &Value) -> Result<Vec<String>, String> {
    DemandeDeMises::deserialize(donnees)
        .map(|d| d.choisies)
        .map_err(|_| "Demande illisible.".to_owned())
}

#[allow(clippy::cast_precision_loss)]
fn part(fait: usize, total: usize) -> f64 {
    fait as f64 / total.max(1) as f64
}

pub(crate) fn installer_windows(_: &Client, donnees: &Value) -> Result<Value, String> {
    let cles = demande_de_mises(donnees)?;
    cles_admises(&cles)?;
    travaux::lancer(move || {
        travaux::avancer(None, "création d'un point de restauration Windows");
        let (point_cree, point) = Windows.point_de_restauration(POINT_AVANT);
        let resultats = windows_update_installation::installer(
            &cles,
            &mut |fait, total, texte| travaux::avancer(Some(part(fait, total)), texte),
            &travaux::annule,
        )?;
        let fait = FaitWindows {
            point_cree,
            point,
            resultats,
        };
        serde_json::to_value(fait).map_err(|e| e.to_string())
    })
}

pub(crate) fn installer_applis(_: &Client, donnees: &Value) -> Result<Value, String> {
    let ids = demande_de_mises(donnees)?;
    ids_admis(&ids)?;
    travaux::lancer(move || {
        travaux::avancer(None, "création d'un point de restauration Windows");
        let (point_cree, point) = Windows.point_de_restauration(POINT_AVANT);
        let resultats = winget::installer(
            &ids,
            &mut |fait, total, texte, avancement| {
                #[allow(clippy::cast_precision_loss)]
                let global = (fait as f64 + avancement.unwrap_or(0.0)) / total.max(1) as f64;
                travaux::avancer(Some(global.min(1.0)), texte);
            },
            &travaux::annule,
        )?;
        let fait = FaitApplis {
            point_cree,
            point,
            resultats,
        };
        serde_json::to_value(fait).map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use aria_pc::profil::{CarteMere, Profil};

    use super::*;

    #[test]
    fn le_journal_dit_l_issue_d_une_mise_a_jour_windows_en_francais() {
        use windows_update_installation::Statut;
        let ligne = |statut, erreur: Option<&str>| {
            ligne_windows(&Resultat {
                cle: "k".to_owned(),
                titre: "KB1".to_owned(),
                statut,
                erreur: erreur.map(str::to_owned),
                redemarrage: false,
            })
        };
        assert_eq!(ligne(Statut::Installee, None), "KB1 : installée");
        assert_eq!(
            ligne(Statut::DejaAJour, None),
            "KB1 : plus proposée par Windows (déjà installée ou remplacée)"
        );
        assert_eq!(ligne(Statut::Echec, Some("refus")), "KB1 : échec (refus)");
        assert_eq!(ligne(Statut::Annulee, None), "KB1 : annulée");
    }

    #[test]
    fn le_journal_dit_l_issue_d_une_appli_en_francais() {
        use winget::Statut;
        let ligne = |statut, erreur: Option<&str>| {
            ligne_appli(&winget::Resultat {
                id: "Outil.Test".to_owned(),
                nom: "Outil".to_owned(),
                statut,
                erreur: erreur.map(str::to_owned),
                redemarrage: false,
            })
        };
        assert_eq!(ligne(Statut::Installee, None), "Outil : mise à jour");
        assert_eq!(ligne(Statut::DejaAJour, None), "Outil : déjà à jour");
        assert_eq!(ligne(Statut::Echec, Some("refus")), "Outil : échec (refus)");
        assert_eq!(ligne(Statut::Annulee, None), "Outil : annulée");
    }

    #[test]
    fn la_recherche_du_bios_est_une_adresse_https_codee() {
        let profil = Profil {
            carte_mere: CarteMere {
                fabricant: "Micro-Star International Co., Ltd.".to_owned(),
                produit: "MAG Z690 TOMAHAWK WIFI (MS-7D32)".to_owned(),
                bios_version: "H.L0".to_owned(),
                bios_date: time::Date::from_calendar_date(2025, time::Month::April, 15).ok(),
            },
            ..Profil::default()
        };
        let mut avis = Vec::new();
        let guide = Guide::pour(&profil.carte_mere.fabricant, &mut avis);
        let vue = bios_de(&profil, &guide);
        assert_eq!(vue.version, "BIOS H.L0 du 15/04/2025");
        assert!(
            vue.recherche.starts_with("https://www.google.com/search?q="),
            "{}",
            vue.recherche
        );
        assert!(
            !vue.recherche.contains(' ') && !vue.recherche.contains('('),
            "{}",
            vue.recherche
        );
        assert!(vue.detail.contains("ne peut pas savoir"), "{}", vue.detail);
    }

    /// Une vraie requête vers le site de NVIDIA et GitHub : `cargo test -p aria-appli -- --ignored --nocapture`.
    #[test]
    #[ignore = "demande le dernier pilote au site de NVIDIA"]
    fn le_vrai_service_de_nvidia_repond() {
        let dernier = chercher_le_dernier("NVIDIA GeForce RTX 4080 SUPER", false, 26_300).unwrap();
        println!("{dernier:?}");
        assert!(game_ready::est_plus_recent(&dernier.version, "400.0"));
        assert!(
            liens::verifier_adresse(&dernier.telechargement, HOTES_DES_LIENS).is_ok(),
            "{}",
            dernier.telechargement
        );
        assert!(
            dernier
                .details
                .is_some_and(|u| liens::verifier_adresse(&u, HOTES_DES_LIENS).is_ok())
        );
    }

    #[test]
    fn un_texte_se_code_pour_une_adresse() {
        assert_eq!(
            encoder("MSI MAG Z690 (MS-7D32) é"),
            "MSI%20MAG%20Z690%20%28MS-7D32%29%20%C3%A9"
        );
        assert_eq!(encoder("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn les_hotes_des_liens_sont_bien_formes() {
        assert!(aria_coeur::liens::verifier_hotes(HOTES_DES_LIENS).is_ok());
    }
}
