//! La date du dernier correctif de Windows, d'après l'historique de Windows Update. Lecture seule.

// Tout ce module appelle l'API COM de Windows Update : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit
// ce qui le rend sûr.
#![allow(unsafe_code)]

use time::{Date, Duration, Month};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::UpdateAgent::{
    IUpdateHistoryEntry, IUpdateHistoryEntry2, IUpdateSession, UpdateSession,
};
use windows::core::Interface;

use crate::lecture;
use crate::profil::Correctifs;

/// Les entrées les plus récentes suffisent : un correctif sort chaque mois.
const ENTREES: i32 = 300;

/// COM initialisé sur ce fil, le temps de la lecture.
struct Com(bool);

impl Com {
    fn ouvrir() -> Self {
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

/// La date d'une automation OLE : des jours depuis le 30 décembre 1899.
fn jour(date: f64) -> Option<Date> {
    if !(1.0..200_000.0).contains(&date) {
        return None;
    }
    let origine = Date::from_calendar_date(1899, Month::December, 30).ok()?;
    // `as` borne un flottant à l'intervalle de l'entier, déjà serré ci-dessus.
    origine.checked_add(Duration::days(date.floor() as i64))
}

/// La date de l'entrée si elle est un correctif de Windows installé avec succès.
fn correctif(entree: &IUpdateHistoryEntry) -> Option<Date> {
    // SAFETY : lectures sur une entrée valide.
    let (operation, resultat, date, titre) = unsafe {
        (
            entree.Operation().ok()?.0,
            entree.ResultCode().ok()?.0,
            entree.Date().ok()?,
            entree.Title().ok()?.display().to_string(),
        )
    };
    // Ancienne version de l'agent : sans catégories, le filtre sur le titre suffit.
    let categories: Vec<String> = entree
        .cast::<IUpdateHistoryEntry2>()
        .ok()
        .and_then(|e| {
            // SAFETY : lecture de la collection d'une entrée valide.
            unsafe {
                let categories = e.Categories().ok()?;
                let nombre = categories.Count().ok()?;
                Some(
                    (0..nombre)
                        .filter_map(|i| categories.get_Item(i).ok()?.CategoryID().ok())
                        .map(|c| c.display().to_string())
                        .collect(),
                )
            }
        })
        .unwrap_or_default();
    lecture::est_correctif(operation, resultat, &categories, &titre)
        .then(|| jour(date))
        .flatten()
}

fn dernier_correctif() -> windows::core::Result<Option<Date>> {
    // SAFETY : COM est initialisé sur ce fil par l'appelant ; chaque objet vient du précédent.
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_ALL)?;
        let recherche = session.CreateUpdateSearcher()?;
        let total = recherche.GetTotalHistoryCount()?;
        if total <= 0 {
            return Ok(None);
        }
        let historique = recherche.QueryHistory(0, total.min(ENTREES))?;
        Ok((0..historique.Count()?)
            .filter_map(|i| historique.get_Item(i).ok())
            .filter_map(|e| correctif(&e))
            .max())
    }
}

/// `None` si l'historique est illisible.
pub(super) fn lire(avis: &mut Vec<String>) -> Option<Correctifs> {
    let _com = Com::ouvrir();
    match dernier_correctif() {
        Ok(dernier) => Some(Correctifs { dernier }),
        Err(e) => {
            avis.push(format!("Historique de Windows Update illisible : {e}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_date_d_automation_se_convertit() {
        assert_eq!(
            jour(45_658.5),
            Date::from_calendar_date(2025, Month::January, 1).ok()
        );
        assert_eq!(jour(0.0), None);
        assert_eq!(jour(f64::NAN), None);
    }
}
