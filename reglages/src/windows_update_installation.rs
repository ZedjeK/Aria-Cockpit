//! L'installation des mises à jour de Windows Update cochées : l'agent officiel de Windows, un élément à la fois,
//! téléchargement puis installation. La recherche et le classement sont dans `aria_pc::windows_update` ; les éléments
//! se retrouvent ici par leur identifiant, à une nouvelle recherche : un objet COM ne passe pas d'une commande à l'autre.

// Tout ce module appelle l'API COM de Windows Update : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce
// qui le rend sûr.
#![allow(unsafe_code)]

use std::collections::HashMap;

use aria_pc::windows_update::{Com, decrire_l_erreur, texte_de};
use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::UpdateAgent::{
    IUpdate, IUpdateCollection, IUpdateSession, UpdateCollection, UpdateSession,
};
use windows::core::BSTR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Statut {
    Installee,
    /// Windows ne la propose plus : elle est déjà installée, ou remplacée.
    DejaAJour,
    Echec,
    Annulee,
}

/// Ce qu'une mise à jour a donné.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resultat {
    pub cle: String,
    pub titre: String,
    pub statut: Statut,
    pub erreur: Option<String>,
    pub redemarrage: bool,
}

/// Les codes de résultat de l'agent : 2 réussie, 3 réussie avec des erreurs, 4 échouée, 5 interrompue.
fn est_une_reussite(code: i32) -> bool {
    matches!(code, 2 | 3)
}

fn texte_du_code(code: i32) -> String {
    match code {
        3 => "réussie avec des erreurs".to_owned(),
        4 => "échouée".to_owned(),
        5 => "interrompue".to_owned(),
        autre => format!("code {autre}"),
    }
}

fn resultat(cle: &str, titre: &str, statut: Statut, erreur: Option<String>, redemarrage: bool) -> Resultat {
    Resultat {
        cle: cle.to_owned(),
        titre: titre.to_owned(),
        statut,
        erreur,
        redemarrage,
    }
}

/// Télécharge puis installe une mise à jour.
fn installer_une(session: &IUpdateSession, mise: &IUpdate, cle: &str) -> Resultat {
    // SAFETY : COM est initialisé sur ce fil ; les objets viennent de la session de la recherche en cours.
    unsafe {
        let titre = mise.Title().map(|t| t.display().to_string()).unwrap_or_default();
        let echec = |e: String| resultat(cle, &titre, Statut::Echec, Some(e), false);
        if mise.EulaAccepted().is_ok_and(|a| !a.as_bool())
            && let Err(e) = mise.AcceptEula()
        {
            return echec(texte_de(&e));
        }
        let collection: IUpdateCollection = match CoCreateInstance(&UpdateCollection, None, CLSCTX_ALL) {
            Ok(c) => c,
            Err(e) => return echec(texte_de(&e)),
        };
        if let Err(e) = collection.Add(mise) {
            return echec(texte_de(&e));
        }
        if mise.IsDownloaded().is_ok_and(|d| !d.as_bool()) {
            let telechargement = session.CreateUpdateDownloader().and_then(|d| {
                d.SetUpdates(&collection)?;
                d.Download()
            });
            match telechargement.and_then(|r| r.ResultCode()) {
                Ok(code) if est_une_reussite(code.0) => {}
                Ok(code) => return echec(format!("Téléchargement impossible ({}).", texte_du_code(code.0))),
                Err(e) => return echec(texte_de(&e)),
            }
        }
        let installation = session.CreateUpdateInstaller().and_then(|i| {
            i.SetUpdates(&collection)?;
            i.Install()
        });
        let installation = match installation {
            Ok(i) => i,
            Err(e) => return echec(texte_de(&e)),
        };
        let code = installation.ResultCode().map_or(4, |c| c.0);
        let redemarrage = installation.RebootRequired().is_ok_and(|r| r.as_bool());
        if est_une_reussite(code) {
            return resultat(cle, &titre, Statut::Installee, None, redemarrage);
        }
        let erreur = installation
            .GetUpdateResult(0)
            .and_then(|r| r.HResult())
            .ok()
            .filter(|h| *h != 0)
            .map_or_else(
                || format!("Installation {}.", texte_du_code(code)),
                |h| decrire_l_erreur(u32::from_ne_bytes(h.to_ne_bytes())),
            );
        resultat(cle, &titre, Statut::Echec, Some(erreur), false)
    }
}

/// Installe les mises à jour de ces identifiants, dans l'ordre. `progression` reçoit (faites, total, titre) ; `annule`
/// arrête avant l'élément suivant.
///
/// # Errors
/// Windows Update est injoignable : la raison, en français. Un échec d'une mise à jour ne vient pas ici : il est dans
/// son résultat.
pub fn installer(
    cles: &[String],
    progression: &mut dyn FnMut(usize, usize, &str),
    annule: &dyn Fn() -> bool,
) -> Result<Vec<Resultat>, String> {
    let _com = Com::ouvrir();
    // SAFETY : COM est initialisé sur ce fil ; chaque objet vient du précédent.
    unsafe {
        let session: IUpdateSession =
            CoCreateInstance(&UpdateSession, None, CLSCTX_ALL).map_err(|e| texte_de(&e))?;
        let _ = session.SetClientApplicationID(&BSTR::from("Aria Cockpit"));
        let recherche = session.CreateUpdateSearcher().map_err(|e| texte_de(&e))?;
        let trouvees = recherche
            .Search(&BSTR::from("IsInstalled=0 and IsHidden=0"))
            .and_then(|r| r.Updates())
            .map_err(|e| texte_de(&e))?;
        let mut par_cle: HashMap<String, IUpdate> = HashMap::new();
        for i in 0..trouvees.Count().map_err(|e| texte_de(&e))? {
            if let Ok(mise) = trouvees.get_Item(i)
                && let Ok(id) = mise.Identity().and_then(|i| i.UpdateID())
            {
                par_cle.insert(id.display().to_string(), mise);
            }
        }
        let mut resultats = Vec::new();
        for (rang, cle) in cles.iter().enumerate() {
            let Some(mise) = par_cle.get(cle) else {
                resultats.push(resultat(cle, cle, Statut::DejaAJour, None, false));
                continue;
            };
            let titre = mise.Title().map(|t| t.display().to_string()).unwrap_or_default();
            if annule() {
                resultats.push(resultat(cle, &titre, Statut::Annulee, None, false));
                continue;
            }
            progression(
                rang,
                cles.len(),
                &format!("{titre} : téléchargement puis installation…"),
            );
            resultats.push(installer_une(&session, mise, cle));
        }
        progression(cles.len(), cles.len(), "Terminé");
        Ok(resultats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_codes_de_l_agent_se_lisent() {
        assert!(est_une_reussite(2) && est_une_reussite(3));
        assert!(!est_une_reussite(4) && !est_une_reussite(5) && !est_une_reussite(0));
        assert_eq!(texte_du_code(4), "échouée");
        assert_eq!(texte_du_code(99), "code 99");
    }
}
