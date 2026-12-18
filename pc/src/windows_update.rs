//! Windows Update par l'interface officielle de Windows (« Windows Update Agent », COM) : chercher ce qui est proposé,
//! lire l'historique. L'installation est dans `aria-reglages`. Rien n'est coché d'office qui pourrait faire du tort :
//! ni les pilotes (ils peuvent remplacer un pilote NVIDIA plus récent), ni les nouvelles versions de Windows, ni les
//! préversions facultatives.

// Tout ce module appelle l'API COM de Windows Update : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce
// qui le rend sûr.
#![allow(unsafe_code)]

use std::collections::{BTreeSet, HashSet};

use serde::Serialize;
use time::{Date, Duration, Month, PrimitiveDateTime, Time};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::UpdateAgent::{IUpdate, IUpdate2, IUpdate3, IUpdateSession, UpdateSession};
use windows::core::{BSTR, Interface};

/// Classifications (identifiants fixes de Microsoft, indépendants de la langue de Windows).
const SECURITE: &str = "0FA1201D-4330-4FA8-8AE9-B877473B6441";
const DEFINITIONS: &str = "E0789628-CE08-4437-BE74-2495B842F43B";
const MISES_A_NIVEAU: &str = "3689BDC8-B205-4AF4-8D4A-A63924C5E9D5";
const PAQUETS: &str = "B54E7D24-7ADD-428F-8B75-90A396FA584F";
const PILOTES: &str = "EBFC1FC5-71A4-4F7B-9ACA-3B9A503104A0";
/// Définitions antivirus et plateforme de Defender : ce ne sont pas des correctifs de Windows.
const KB_DEFENDER: [&str; 4] = ["2267602", "4052623", "2311978", "915597"];
const KB_DEFINITIONS: &str = "2267602";
/// Les identifiants que cette appli (et la 0.30) donne à ses sessions : ce que Windows fait seul signe autrement.
const SESSIONS_D_ARIA: [&str; 3] = ["Aria Cockpit", "Aria", "Aria-Cockpit"];

/// Ce qu'une mise à jour est, pour la page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drapeaux {
    pub securite: bool,
    pub redemarrage: bool,
    /// Une nouvelle version de Windows.
    pub majeure: bool,
    /// Une préversion facultative.
    pub facultative: bool,
    pub pilote: bool,
    pub definitions: bool,
}

/// Une mise à jour proposée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MiseAJour {
    /// L'identifiant de Windows Update : l'installation le retrouve à la recherche suivante.
    pub cle: String,
    pub titre: String,
    pub kb: Option<String>,
    pub raison: String,
    pub octets: u64,
    pub drapeaux: Drapeaux,
    pub par_defaut: bool,
    pub details: Option<String>,
    pub lien: Option<String>,
    pub failles: Vec<String>,
}

/// L'article de Microsoft sur une mise à jour.
#[must_use]
pub fn article_de_kb(kb: &str) -> String {
    format!(
        "https://support.microsoft.com/help/{}",
        kb.to_uppercase().trim_start_matches("KB")
    )
}

/// Le numéro d'article : « KB5127936 », ou « 2267602 Ko » sur un Windows en français (« KB » y est traduit).
#[must_use]
pub fn kb_du_titre(titre: &str) -> Option<String> {
    let mots: Vec<&str> = titre
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    let chiffres = |m: &str| (6..=8).contains(&m.len()) && m.chars().all(|c| c.is_ascii_digit());
    for (i, mot) in mots.iter().enumerate() {
        // « KB5127936 » d'un bloc, ou « KB 5127936 » en deux.
        if let Some(reste) = mot
            .strip_prefix("KB")
            .or_else(|| mot.strip_prefix("kb"))
            .or_else(|| mot.strip_prefix("Kb"))
        {
            if chiffres(reste) {
                return Some(reste.to_owned());
            }
            if reste.is_empty() && mots.get(i + 1).is_some_and(|m| chiffres(m)) {
                return mots.get(i + 1).map(|m| (*m).to_owned());
            }
        }
        if chiffres(mot) && mots.get(i + 1).is_some_and(|m| m.eq_ignore_ascii_case("ko")) {
            return Some((*mot).to_owned());
        }
    }
    None
}

/// Une adresse absolue en HTTPS ou HTTP, sinon rien (chemin local, `file:`, commande…). Les entités HTML que Windows
/// Update laisse dans certaines adresses (« &amp; ») sont décodées.
#[must_use]
pub fn adresse_sure(texte: &str) -> Option<String> {
    let propre = texte.trim().replace("&amp;", "&");
    let minuscules = propre.to_lowercase();
    let valide = (minuscules.starts_with("https://") || minuscules.starts_with("http://"))
        && !propre
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>');
    valide.then_some(propre)
}

/// Lien d'une mise à jour proposée : la page « plus d'infos » que Microsoft y attache, sinon l'article de la KB (sauf
/// définitions de Defender, qui n'en ont pas), sinon la page de support.
fn lien_de(plus_d_infos: &[String], kb: Option<&str>, support: &str) -> Option<String> {
    plus_d_infos
        .iter()
        .find_map(|u| adresse_sure(u))
        .or_else(|| kb.filter(|k| !KB_DEFENDER.contains(k)).map(article_de_kb))
        .or_else(|| adresse_sure(support))
}

/// Une description sur une ligne, ou rien si elle est vide ou ne dit rien de plus que le titre.
#[must_use]
pub fn description_nette(description: &str, titre: &str) -> Option<String> {
    let texte = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if texte.is_empty() || texte.eq_ignore_ascii_case(titre.trim()) {
        return None;
    }
    // Mises à jour du Store : la description n'est qu'un identifiant technique.
    (!(est_du_store(&texte).is_some() && !texte.contains(' '))).then_some(texte)
}

/// « 9NRZT3Q9R3DL-Microsoft.WindowsAppRuntime.2 » : le nom, après l'identifiant du Store.
fn est_du_store(titre: &str) -> Option<&str> {
    let (identifiant, nom) = titre.trim().split_once('-')?;
    (identifiant.len() == 12
        && identifiant
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        && !nom.is_empty())
    .then_some(nom)
}

/// Un titre lisible dans l'historique : les mises à jour du Microsoft Store perdent leur identifiant technique.
#[must_use]
pub fn titre_lisible(titre: &str) -> String {
    est_du_store(titre).map_or_else(
        || titre.trim().to_owned(),
        |nom| format!("Microsoft Store · {nom}"),
    )
}

/// Ce qui est coché d'office : sécurité, correctifs et antivirus. Jamais les pilotes (ils peuvent remplacer un pilote
/// NVIDIA plus récent), les nouvelles versions de Windows ni les préversions facultatives.
#[must_use]
pub fn classer(
    est_un_pilote: bool,
    seulement_en_parcourant: bool,
    classes: &HashSet<String>,
    gravite_msrc: &str,
    titre: &str,
    redemarrage: bool,
) -> (Drapeaux, bool, String) {
    let base = Drapeaux {
        redemarrage,
        ..Drapeaux::default()
    };
    let titre_bas = titre.to_lowercase();
    if est_un_pilote || classes.contains(PILOTES) {
        return (
            Drapeaux { pilote: true, ..base },
            false,
            "Pilote proposé par Windows Update : il peut remplacer un pilote plus récent installé par le fabricant \
             (NVIDIA, Intel…). À installer en connaissance de cause."
                .to_owned(),
        );
    }
    if classes.contains(MISES_A_NIVEAU)
        || classes.contains(PAQUETS)
        || titre_bas.contains("feature update")
        || titre_bas.contains("fonctionnalités")
    {
        return (
            Drapeaux {
                majeure: true,
                redemarrage: true,
                ..base
            },
            false,
            "Nouvelle version de Windows : installation longue avec plusieurs redémarrages. À lancer quand tu as le temps."
                .to_owned(),
        );
    }
    if seulement_en_parcourant {
        return (
            Drapeaux { facultative: true, ..base },
            false,
            "Mise à jour facultative (préversion) : elle anticipe le correctif du mois suivant ; mieux vaut attendre sa \
             version définitive."
                .to_owned(),
        );
    }
    if classes.contains(SECURITE) || !gravite_msrc.trim().is_empty() {
        let niveau = match gravite_msrc {
            "Critical" => " critiques",
            "Important" => " importantes",
            _ => "",
        };
        return (
            Drapeaux {
                securite: true,
                ..base
            },
            true,
            format!("Corrige des failles de sécurité{niveau}."),
        );
    }
    if classes.contains(DEFINITIONS) {
        return (
            Drapeaux {
                definitions: true,
                ..base
            },
            true,
            "Définitions antivirus de Microsoft Defender.".to_owned(),
        );
    }
    (
        base,
        true,
        "Correctifs de fiabilité de Windows ou de ses composants.".to_owned(),
    )
}

/// Ce qu'une erreur de Windows Update veut dire, en français.
#[must_use]
pub fn decrire_l_erreur(code: u32) -> String {
    match code {
        0x8024_402C | 0x8007_2EFD | 0x8007_2EE2 | 0x8007_2EE7 | 0x8024_401C | 0x8024_4022 => {
            "Windows Update est injoignable (connexion internet ou proxy).".to_owned()
        }
        0x8024_002E => "Windows Update est désactivé par une stratégie de l'organisation.".to_owned(),
        0x8024_0016 => {
            "Une autre installation est en cours, ou un redémarrage est attendu : redémarre puis réessaie."
                .to_owned()
        }
        0x8007_0422 => "Le service Windows Update est désactivé.".to_owned(),
        0x8024_001E => "Le service Windows Update s'est arrêté pendant l'opération.".to_owned(),
        0x8024_0044 | 0x8007_0005 => "Accès refusé : droits administrateur nécessaires.".to_owned(),
        0x8007_0070 => "Espace disque insuffisant.".to_owned(),
        autre => format!("Erreur Windows Update 0x{autre:08X}."),
    }
}

/// Le texte d'une erreur de COM.
#[must_use]
pub fn texte_de(erreur: &windows::core::Error) -> String {
    // `HRESULT` est signé : sa valeur binaire est celle des codes ci-dessus.
    decrire_l_erreur(u32::from_ne_bytes(erreur.code().0.to_ne_bytes()))
}

/// COM initialisé sur ce fil, le temps du travail.
pub struct Com(bool);

impl Com {
    #[must_use]
    pub fn ouvrir() -> Self {
        // SAFETY : initialisation du fil courant ; elle n'est défaite que si elle a réussi.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY : apparie l'initialisation réussie de ce fil ; les objets COM sont déjà rendus.
            unsafe { CoUninitialize() };
        }
    }
}

fn texte_com(valeur: windows::core::Result<BSTR>) -> String {
    valeur.map(|b| b.display().to_string()).unwrap_or_default()
}

/// Les chaînes d'une collection de l'agent (liens, failles) ; vide si cette version de l'agent n'a pas la propriété.
fn chaines(
    collection: windows::core::Result<windows::Win32::System::UpdateAgent::IStringCollection>,
) -> Vec<String> {
    let Ok(collection) = collection else {
        return Vec::new();
    };
    // SAFETY : lectures sur une collection valide.
    unsafe {
        let nombre = collection.Count().unwrap_or(0);
        (0..nombre)
            .filter_map(|i| collection.get_Item(i).ok())
            .map(|b| b.display().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

fn en_mise_a_jour(m: &IUpdate) -> windows::core::Result<MiseAJour> {
    // SAFETY : lectures sur une mise à jour valide, issue de la recherche en cours.
    unsafe {
        let titre = texte_com(m.Title());
        let classes: HashSet<String> = {
            let categories = m.Categories()?;
            (0..categories.Count()?)
                .filter_map(|i| categories.get_Item(i).ok())
                .filter(|c| texte_com(c.Type()) == "UpdateClassification")
                .map(|c| texte_com(c.CategoryID()).to_uppercase())
                .collect()
        };
        let kb = chaines(m.KBArticleIDs()).into_iter().next();
        let redemarrage = m
            .InstallationBehavior()
            .and_then(|b| b.RebootBehavior())
            .is_ok_and(|r| r.0 != 0);
        let (drapeaux, par_defaut, raison) = classer(
            m.Type().is_ok_and(|t| t.0 == 2),
            m.cast::<IUpdate3>()
                .and_then(|u| u.BrowseOnly())
                .is_ok_and(|b| b.as_bool()),
            &classes,
            &texte_com(m.MsrcSeverity()),
            &titre,
            redemarrage,
        );
        let cle = m
            .Identity()
            .and_then(|i| i.UpdateID())
            .map(|b| b.display().to_string())
            .unwrap_or_default();
        let octets = m
            .MaxDownloadSize()
            .ok()
            .map_or(0, |d| decimal_vers_octets(d.Anonymous2.Lo64, d.Hi32));
        let description = texte_com(m.Description());
        let infos = chaines(m.MoreInfoUrls());
        let mut failles: Vec<String> = chaines(m.cast::<IUpdate2>().and_then(|u| u.CveIDs()));
        failles.sort();
        failles.dedup();
        Ok(MiseAJour {
            cle,
            kb: kb.as_ref().map(|k| format!("KB{k}")),
            raison,
            octets,
            drapeaux,
            par_defaut,
            details: description_nette(&description, &titre),
            lien: lien_de(&infos, kb.as_deref(), &texte_com(m.SupportUrl())),
            failles,
            titre,
        })
    }
}

/// Un `DECIMAL` d'automation qui porte un entier : sa partie basse sur 64 bits, ou rien s'il déborde.
fn decimal_vers_octets(bas: u64, haut: u32) -> u64 {
    if haut == 0 { bas } else { u64::MAX }
}

/// Ce que Windows Update propose, hors mises à jour masquées. Bloquant (de 10 à 60 s) : hors du fil de la fenêtre.
///
/// # Errors
/// Windows Update est injoignable ou désactivé : la raison, en français.
pub fn chercher() -> Result<Vec<MiseAJour>, String> {
    let _com = Com::ouvrir();
    // SAFETY : COM est initialisé sur ce fil ; chaque objet vient du précédent.
    unsafe {
        let session: IUpdateSession =
            CoCreateInstance(&UpdateSession, None, CLSCTX_ALL).map_err(|e| texte_de(&e))?;
        let _ = session.SetClientApplicationID(&BSTR::from("Aria Cockpit"));
        let recherche = session.CreateUpdateSearcher().map_err(|e| texte_de(&e))?;
        let resultat = recherche
            .Search(&BSTR::from("IsInstalled=0 and IsHidden=0"))
            .map_err(|e| texte_de(&e))?;
        // 4 : échec, 5 : interrompue.
        if matches!(resultat.ResultCode().map(|c| c.0), Ok(4 | 5)) {
            return Err("La recherche Windows Update a échoué.".to_owned());
        }
        let mises = resultat.Updates().map_err(|e| texte_de(&e))?;
        let nombre = mises.Count().map_err(|e| texte_de(&e))?;
        Ok((0..nombre)
            .filter_map(|i| mises.get_Item(i).ok())
            .filter_map(|m| en_mise_a_jour(&m).ok())
            .collect())
    }
}

// ─── L'historique ───────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Issue {
    Reussie,
    ReussieAvecErreurs,
    Echouee,
    Interrompue,
    EnCours,
}

impl Issue {
    fn de(code: i32) -> Self {
        match code {
            2 => Self::Reussie,
            3 => Self::ReussieAvecErreurs,
            4 => Self::Echouee,
            5 => Self::Interrompue,
            _ => Self::EnCours,
        }
    }
}

/// Une ligne de l'historique de Windows Update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    /// « 2026-12-10T21:30:00 », à l'heure du PC ; sert à trier.
    pub le: String,
    pub quand: String,
    pub titre: String,
    pub desinstallation: bool,
    pub issue: Issue,
    /// Installée depuis Aria Cockpit, et non par Windows lui-même en arrière-plan.
    pub par_aria: bool,
    pub lien: Option<String>,
}

/// L'historique prêt à afficher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Historique {
    pub operations: Vec<Operation>,
    /// Définitions de Defender masquées : seule la plus récente est gardée.
    pub definitions_regroupees: usize,
}

/// Garde les `max` plus récentes, définitions de Defender regroupées : elles arrivent plusieurs fois par jour et
/// noieraient le reste.
#[must_use]
pub fn regrouper(operations: Vec<Operation>, max: usize) -> Historique {
    let mut gardees = Vec::new();
    let mut regroupees = 0;
    let mut definitions_vues = false;
    for operation in operations {
        if gardees.len() == max {
            break;
        }
        if kb_du_titre(&operation.titre).as_deref() == Some(KB_DEFINITIONS) && !operation.desinstallation {
            if definitions_vues {
                regroupees += 1;
                continue;
            }
            definitions_vues = true;
        }
        gardees.push(operation);
    }
    Historique {
        operations: gardees,
        definitions_regroupees: regroupees,
    }
}

/// La date d'une automation OLE : des jours depuis le 30 décembre 1899, avec la fraction du jour.
fn date_et_heure(date: f64) -> Option<PrimitiveDateTime> {
    if !(1.0..200_000.0).contains(&date) {
        return None;
    }
    let origine = Date::from_calendar_date(1899, Month::December, 30).ok()?;
    // `as` borne un flottant à l'intervalle de l'entier, déjà serré ci-dessus.
    let jours = date.floor() as i64;
    let secondes = ((date - date.floor()) * 86_400.0).round() as i64;
    let jour = origine.checked_add(Duration::days(jours))?;
    let secondes = u32::try_from(secondes.clamp(0, 86_399)).ok()?;
    let heure = Time::from_hms(
        u8::try_from(secondes / 3600).ok()?,
        u8::try_from(secondes % 3600 / 60).ok()?,
        u8::try_from(secondes % 60).ok()?,
    )
    .ok()?;
    Some(PrimitiveDateTime::new(jour, heure))
}

fn lire_l_operation(entree: &windows::Win32::System::UpdateAgent::IUpdateHistoryEntry) -> Option<Operation> {
    // SAFETY : lectures sur une entrée valide.
    unsafe {
        let titre = entree.Title().ok()?.display().to_string();
        if titre.is_empty() {
            return None;
        }
        // L'agent note les dates en UTC : elles se convertissent à l'heure du PC.
        let utc = date_et_heure(entree.Date().ok()?)?.assume_utc();
        let le = utc.to_offset(crate::diagnostic::maintenant().offset());
        let kb = kb_du_titre(&titre);
        let lien = kb
            .as_deref()
            .filter(|k| !KB_DEFENDER.contains(k))
            .map(article_de_kb)
            .or_else(|| adresse_sure(&texte_com(entree.SupportUrl())));
        let session = texte_com(entree.ClientApplicationID());
        Some(Operation {
            le: format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                le.year(),
                u8::from(le.month()),
                le.day(),
                le.hour(),
                le.minute(),
                le.second()
            ),
            quand: format!(
                "{:02}/{:02}/{:04} {:02}:{:02}",
                le.day(),
                u8::from(le.month()),
                le.year(),
                le.hour(),
                le.minute()
            ),
            titre: titre_lisible(&titre),
            desinstallation: entree.Operation().ok()?.0 == 2,
            issue: Issue::de(entree.ResultCode().ok()?.0),
            par_aria: SESSIONS_D_ARIA
                .iter()
                .any(|s| s.eq_ignore_ascii_case(session.trim())),
            lien,
        })
    }
}

/// Les dernières opérations de Windows Update, la plus récente d'abord.
///
/// # Errors
/// Windows Update est illisible.
pub fn lire_l_historique(max: usize) -> Result<Historique, String> {
    let _com = Com::ouvrir();
    // SAFETY : COM est initialisé sur ce fil ; chaque objet vient du précédent.
    let operations = unsafe {
        let session: IUpdateSession =
            CoCreateInstance(&UpdateSession, None, CLSCTX_ALL).map_err(|e| texte_de(&e))?;
        let recherche = session.CreateUpdateSearcher().map_err(|e| texte_de(&e))?;
        let total = recherche.GetTotalHistoryCount().map_err(|e| texte_de(&e))?;
        if total <= 0 {
            return Ok(Historique {
                operations: Vec::new(),
                definitions_regroupees: 0,
            });
        }
        let demandees = i32::try_from(max.saturating_mul(4))
            .unwrap_or(i32::MAX)
            .min(total);
        let historique = recherche.QueryHistory(0, demandees).map_err(|e| texte_de(&e))?;
        let nombre = historique.Count().map_err(|e| texte_de(&e))?;
        let mut operations: Vec<Operation> = (0..nombre)
            .filter_map(|i| historique.get_Item(i).ok())
            .filter_map(|e| lire_l_operation(&e))
            .collect();
        operations.sort_by(|a, b| b.le.cmp(&a.le));
        operations
    };
    Ok(regrouper(operations, max))
}

/// Les numéros d'article d'un ensemble de mises à jour : sert aux tests et au rapport.
#[must_use]
pub fn kb_de(mises: &[MiseAJour]) -> BTreeSet<String> {
    mises.iter().filter_map(|m| m.kb.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn les_numeros_d_article_se_lisent_en_anglais_comme_en_francais() {
        assert_eq!(
            kb_du_titre("2026-12 Cumulative Update for Windows 11 (KB5127936)").as_deref(),
            Some("5127936")
        );
        assert_eq!(
            kb_du_titre("Mise à jour de sécurité 2267602 Ko").as_deref(),
            Some("2267602")
        );
        assert_eq!(
            kb_du_titre("Mise à jour KB 5001234 pour x").as_deref(),
            Some("5001234")
        );
        assert_eq!(kb_du_titre("9NRZT3Q9R3DL-Microsoft.WindowsAppRuntime.2"), None);
        assert_eq!(kb_du_titre("Pilote Intel 12345"), None);
    }

    #[test]
    fn les_pilotes_les_nouvelles_versions_et_les_previews_ne_sont_jamais_coches() {
        let nu = classes(&[]);
        let (d, coche, _) = classer(true, false, &nu, "", "Pilote", false);
        assert!((d.pilote, coche) == (true, false));
        let (d, coche, _) = classer(false, false, &classes(&[PILOTES]), "", "x", true);
        assert!((d.pilote, d.redemarrage, coche) == (true, true, false));
        let (d, coche, raison) = classer(
            false,
            false,
            &classes(&[MISES_A_NIVEAU]),
            "",
            "Windows 11, version 26H1",
            false,
        );
        assert!(d.majeure && d.redemarrage && !coche, "{raison}");
        let (d, coche, _) = classer(false, false, &nu, "", "2026-12 Feature update", false);
        assert!(d.majeure && !coche);
        let (d, coche, _) = classer(false, true, &classes(&[SECURITE]), "Critical", "x", false);
        assert!(
            d.facultative && !coche,
            "une préversion facultative passe avant la sécurité"
        );
    }

    #[test]
    fn la_securite_les_definitions_et_les_correctifs_sont_coches() {
        let (d, coche, raison) = classer(false, false, &classes(&[SECURITE]), "Critical", "x", true);
        assert!(d.securite && d.redemarrage && coche);
        assert_eq!(raison, "Corrige des failles de sécurité critiques.");
        let (d, _, raison) = classer(false, false, &nu(), "Important", "x", false);
        assert!(d.securite && raison.ends_with("importantes."));
        let (d, coche, _) = classer(false, false, &classes(&[DEFINITIONS]), "", "x", false);
        assert!(d.definitions && coche);
        let (d, coche, raison) = classer(false, false, &nu(), "", "x", false);
        assert_eq!((d, coche), (Drapeaux::default(), true));
        assert!(raison.starts_with("Correctifs de fiabilité"));
    }

    fn nu() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn les_adresses_non_web_sont_refusees_et_les_entites_decodees() {
        assert_eq!(
            adresse_sure("https://support.microsoft.com/help/5127936").as_deref(),
            Some("https://support.microsoft.com/help/5127936")
        );
        assert_eq!(
            adresse_sure(" http://a.fr/?x=1&amp;y=2 ").as_deref(),
            Some("http://a.fr/?x=1&y=2")
        );
        for refusee in [
            "file:///c:/x.exe",
            r"C:\Windows\notepad.exe",
            "javascript:alert(1)",
            "https://a b",
            "calc.exe",
            "",
        ] {
            assert_eq!(adresse_sure(refusee), None, "{refusee}");
        }
    }

    #[test]
    fn le_lien_prefere_la_page_de_microsoft_puis_l_article_puis_le_support() {
        let infos = vec!["pas une adresse".to_owned(), "https://exemple.fr/info".to_owned()];
        assert_eq!(
            lien_de(&infos, Some("5127936"), "").as_deref(),
            Some("https://exemple.fr/info")
        );
        assert_eq!(
            lien_de(&[], Some("5127936"), "").as_deref(),
            Some("https://support.microsoft.com/help/5127936")
        );
        assert_eq!(
            lien_de(&[], Some("2267602"), "https://support.exemple.fr/x").as_deref(),
            Some("https://support.exemple.fr/x")
        );
        assert_eq!(lien_de(&[], None, ""), None);
    }

    #[test]
    fn les_descriptions_et_les_titres_du_store_se_nettoient() {
        assert_eq!(
            description_nette("  Corrige   un\nproblème ", "Titre").as_deref(),
            Some("Corrige un problème")
        );
        assert_eq!(description_nette("TITRE", "Titre"), None);
        assert_eq!(description_nette("9NRZT3Q9R3DL-1152921505702239086", "x"), None);
        assert_eq!(description_nette("", "x"), None);
        assert_eq!(
            titre_lisible("9NRZT3Q9R3DL-Microsoft.WindowsAppRuntime.2"),
            "Microsoft Store · Microsoft.WindowsAppRuntime.2"
        );
        assert_eq!(
            titre_lisible(" Mise à jour cumulative "),
            "Mise à jour cumulative"
        );
    }

    #[test]
    fn les_erreurs_de_windows_update_se_disent_en_francais() {
        assert!(decrire_l_erreur(0x8024_402C).contains("injoignable"));
        assert!(decrire_l_erreur(0x8024_0016).contains("redémarre"));
        assert!(decrire_l_erreur(0x8007_0070).contains("Espace disque"));
        assert_eq!(decrire_l_erreur(0x8000_FFFF), "Erreur Windows Update 0x8000FFFF.");
        // Un HRESULT négatif retrouve son code.
        let erreur = windows::core::Error::from_hresult(windows::core::HRESULT(i32::from_ne_bytes(
            0x8024_0016_u32.to_ne_bytes(),
        )));
        assert!(texte_de(&erreur).contains("autre installation"));
    }

    fn operation(titre: &str, le: &str, desinstallation: bool) -> Operation {
        Operation {
            le: le.to_owned(),
            quand: le.to_owned(),
            titre: titre.to_owned(),
            desinstallation,
            issue: Issue::Reussie,
            par_aria: false,
            lien: None,
        }
    }

    #[test]
    fn les_definitions_de_defender_ne_noient_pas_l_historique() {
        let operations = vec![
            operation("Mise à jour de sécurité 2267602 Ko", "2026-12-11T09:00:00", false),
            operation("Mise à jour de sécurité 2267602 Ko", "2026-12-11T03:00:00", false),
            operation("Mise à jour cumulative KB5127936", "2026-12-10T21:00:00", false),
            operation("Mise à jour de sécurité 2267602 Ko", "2026-12-10T10:00:00", false),
            operation("Désinstallation KB5000001", "2026-12-09T10:00:00", true),
        ];
        let h = regrouper(operations, 10);
        assert_eq!(h.operations.len(), 3);
        assert_eq!(h.definitions_regroupees, 2);
        assert!(h.operations[0].titre.contains("2267602"));
        let court = regrouper(vec![operation("A", "1", false), operation("B", "2", false)], 1);
        assert_eq!(court.operations.len(), 1);
    }

    /// Lit le vrai historique de ce PC : `cargo test -p aria-pc -- --ignored --nocapture windows_update`.
    #[test]
    #[ignore = "lit l'historique de Windows Update du PC"]
    fn le_vrai_historique_se_lit() {
        let h = lire_l_historique(8).expect("l'historique se lit");
        for o in &h.operations {
            println!(
                "{} · {} · {:?} · aria {} · {:?}",
                o.quand, o.titre, o.issue, o.par_aria, o.lien
            );
        }
        println!("définitions regroupées : {}", h.definitions_regroupees);
        assert!(!h.operations.is_empty());
    }

    /// Cherche pour de vrai auprès de Windows Update (10 à 60 s), sans rien installer.
    #[test]
    #[ignore = "interroge Windows Update"]
    fn la_vraie_recherche_aboutit() {
        let mises = chercher().expect("la recherche aboutit");
        for m in &mises {
            println!(
                "{} · {:?} · {} o · coché {} · {}",
                m.titre, m.kb, m.octets, m.par_defaut, m.raison
            );
        }
        println!("{} proposée(s), KB : {:?}", mises.len(), kb_de(&mises));
    }

    #[test]
    fn une_date_d_automation_se_convertit_avec_son_heure() {
        let d = date_et_heure(45_658.5).unwrap();
        assert_eq!(
            (d.year(), u8::from(d.month()), d.day(), d.hour(), d.minute()),
            (2025, 1, 1, 12, 0)
        );
        assert_eq!(date_et_heure(0.0), None);
        assert_eq!(date_et_heure(f64::NAN), None);
        assert_eq!(decimal_vers_octets(1024, 0), 1024);
        assert_eq!(decimal_vers_octets(1, 1), u64::MAX);
    }
}
