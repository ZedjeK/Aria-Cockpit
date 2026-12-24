//! Les travaux longs du processus élevé (mises à jour, nettoyage) : l'interface en lance un, le suit sans trace au
//! journal (décision 0019 du socle) et peut l'annuler. Un seul à la fois. Le travail vit dans le processus élevé, qui
//! s'arrête avec l'interface.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use aria_coeur::canal::Client;
use aria_coeur::fenetre::droits::interroger_eleve;
use aria_coeur::fenetre::taches::Tache;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::AppHandle;

use crate::droits::demander;

pub(crate) const SUIVRE: &str = "travail-suivre";
pub(crate) const ANNULER: &str = "travail-annuler";

/// L'écart entre deux lectures de l'avancement.
const RELECTURE: Duration = Duration::from_millis(500);
/// Le temps laissé à un travail pour s'arrêter quand l'interface disparaît.
const ARRET_MAX: Duration = Duration::from_secs(10);
const TEXTE_MAX: usize = 400;

/// Où en est le travail.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Suivi {
    fait: Option<f64>,
    texte: String,
    fini: Option<Result<Value, String>>,
}

static TRAVAIL: Mutex<Option<Suivi>> = Mutex::new(None);
static ANNULE: AtomicBool = AtomicBool::new(false);

fn travail() -> MutexGuard<'static, Option<Suivi>> {
    TRAVAIL.lock().unwrap_or_else(PoisonError::into_inner)
}

// ─── Côté processus élevé ────────────────────────────────────────────────────────────────────────────────────────

/// Lance `faire` à part et rend la main aussitôt.
pub(crate) fn lancer(
    faire: impl FnOnce() -> Result<Value, String> + Send + 'static,
) -> Result<Value, String> {
    {
        let mut courant = travail();
        if courant.as_ref().is_some_and(|s| s.fini.is_none()) {
            return Err("Un autre travail est déjà en cours.".to_owned());
        }
        *courant = Some(Suivi::default());
        ANNULE.store(false, Ordering::SeqCst);
    }
    std::thread::spawn(move || {
        let issue = faire();
        if let Some(suivi) = travail().as_mut() {
            suivi.fini = Some(issue);
        }
    });
    Ok(Value::Null)
}

/// Depuis le travail : dit où il en est.
pub(crate) fn avancer(fait: Option<f64>, texte: &str) {
    if let Some(suivi) = travail().as_mut() {
        suivi.fait = fait;
        suivi.texte = texte.chars().take(TEXTE_MAX).collect();
    }
}

/// Depuis le travail : faut-il s'arrêter ?
pub(crate) fn annule() -> bool {
    ANNULE.load(Ordering::SeqCst)
}

pub(crate) fn suivre(_: &Client, _: &Value) -> Result<Value, String> {
    let suivi = travail().clone().ok_or("Aucun travail en cours.")?;
    serde_json::to_value(suivi).map_err(|e| e.to_string())
}

pub(crate) fn annuler(_: &Client, _: &Value) -> Result<Value, String> {
    ANNULE.store(true, Ordering::SeqCst);
    Ok(Value::Null)
}

/// L'interface est partie : le travail s'arrête à son prochain point d'arrêt, attendu un moment.
pub(crate) fn arreter() {
    ANNULE.store(true, Ordering::SeqCst);
    let limite = Instant::now() + ARRET_MAX;
    while Instant::now() < limite && travail().as_ref().is_some_and(|s| s.fini.is_none()) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ─── Côté interface ──────────────────────────────────────────────────────────────────────────────────────────────

/// Lance le travail `nom` dans le processus élevé, le suit jusqu'au bout et rend son résultat. `annulation` est
/// relue à chaque pas. À appeler depuis une commande `async`.
pub(crate) fn mener<T: DeserializeOwned>(
    app: &AppHandle,
    nom: &str,
    demande: &impl Serialize,
    avancement: &mut dyn FnMut(Option<f64>, &str),
    annulation: &dyn Fn() -> bool,
) -> Result<T, String> {
    demander::<()>(app, nom, demande)?;
    let mut annonce = false;
    loop {
        std::thread::sleep(RELECTURE);
        if !annonce && annulation() {
            demander::<()>(app, ANNULER, &())?;
            annonce = true;
        }
        let reponse = interroger_eleve(app, SUIVRE, Value::Null)?;
        let suivi: Suivi =
            serde_json::from_value(reponse).map_err(|e| format!("Avancement illisible : {e}"))?;
        avancement(suivi.fait, &suivi.texte);
        if let Some(fini) = suivi.fini {
            return fini
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Résultat illisible : {e}")));
        }
    }
}

/// Rend la tâche et ce qu'a donné son travail. En échec, la termine d'abord avec sa raison : lâchée par un simple `?`,
/// elle se montrerait « interrompue avant la fin ».
///
/// # Errors
/// Celle de `issue`.
pub(crate) fn aboutir<T>(tache: Tache, issue: Result<T, String>) -> Result<(Tache, T), String> {
    match issue {
        Ok(fait) => Ok((tache, fait)),
        Err(raison) => {
            tache.finir(Err(raison.clone()));
            Err(raison)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn client() -> Client {
        Client {
            sid: "S-1-5-21-1-2-3-1001".to_owned(),
        }
    }

    // Un seul essai : le travail est unique dans le processus.
    #[test]
    fn un_seul_travail_a_la_fois_qui_s_annonce_et_s_annule() {
        let (lacher, attendre) = std::sync::mpsc::channel::<()>();
        assert!(
            lancer(move || {
                avancer(Some(0.5), "à moitié");
                let _ = attendre.recv();
                Ok(json!(annule()))
            })
            .is_ok()
        );
        assert!(lancer(|| Ok(Value::Null)).is_err());
        assert!(annuler(&client(), &Value::Null).is_ok());
        drop(lacher);
        arreter();
        let suivi = suivre(&client(), &Value::Null).unwrap();
        assert_eq!(suivi["fini"], json!({ "Ok": true }));
        assert_eq!(suivi["texte"], "à moitié");
        assert!(lancer(|| Ok(Value::Null)).is_ok());
        arreter();
    }
}
