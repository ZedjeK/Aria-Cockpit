//! Ce que la personne faisait au moment d'un incident du pilote (« en jeu sur tel titre », « IA locale », « au repos »…) :
//! le journal de Windows ne le dit pas, et c'est ce qui permet de relier un incident à un réglage. Une note par
//! incident, repéré par l'heure de sa première ligne, dans `incidents-notes.json`.

use std::collections::BTreeMap;
use std::path::Path;

use crate::fichiers;

const FICHIER: &str = "incidents-notes.json";
const TAILLE_MAX: u64 = 256 * 1024;
/// Longueur d'une note, en caractères.
pub const NOTE_MAX: usize = 500;
const NOTES_MAX: usize = 500;

/// Une clé d'incident : « 2026-12-10T21:30:05 ».
fn cle_valide(cle: &str) -> bool {
    const FORME: &str = "dddd-dd-ddTdd:dd:dd";
    cle.len() == FORME.len()
        && cle.chars().zip(FORME.chars()).all(|(c, f)| match f {
            'd' => c.is_ascii_digit(),
            _ => c == f,
        })
}

/// Les notes gardées ; aucune si le fichier est absent ou illisible : il est modifiable sans droits, tout ce qui en
/// vient est revérifié.
#[must_use]
pub fn charger(donnees: &Path) -> BTreeMap<String, String> {
    let Ok(texte) = fichiers::lire_borne(donnees, FICHIER, TAILLE_MAX) else {
        return BTreeMap::new();
    };
    let lues: BTreeMap<String, String> =
        serde_json::from_str(texte.trim_start_matches('\u{feff}')).unwrap_or_default();
    lues.into_iter()
        .filter(|(cle, _)| cle_valide(cle))
        .map(|(cle, note)| (cle, nettoyer(&note)))
        .collect()
}

fn nettoyer(note: &str) -> String {
    let propre: String = note
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    propre.trim().chars().take(NOTE_MAX).collect()
}

/// Garde la note d'un incident ; une note vide l'efface.
///
/// # Errors
/// Clé qui n'est pas celle d'un incident, trop de notes, ou écriture impossible.
pub fn noter(donnees: &Path, cle: &str, note: &str) -> Result<(), String> {
    if !cle_valide(cle) {
        return Err("Cet incident n'est pas reconnu.".to_owned());
    }
    let mut notes = charger(donnees);
    let texte = nettoyer(note);
    if texte.is_empty() {
        notes.remove(cle);
    } else {
        if notes.len() >= NOTES_MAX && !notes.contains_key(cle) {
            return Err("Trop de notes : efface-en avant d'en ajouter.".to_owned());
        }
        notes.insert(cle.to_owned(), texte);
    }
    let json = serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?;
    fichiers::reecrire(donnees, FICHIER, json.as_bytes()).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_note_se_garde_se_remplace_et_s_efface() {
        let dossier = tempfile::tempdir().unwrap();
        let cle = "2026-12-10T21:30:05";
        noter(dossier.path(), cle, "  en jeu\nsur un titre lourd ").unwrap();
        assert_eq!(charger(dossier.path())[cle], "en jeu sur un titre lourd");
        noter(dossier.path(), cle, "au repos").unwrap();
        assert_eq!(charger(dossier.path())[cle], "au repos");
        noter(dossier.path(), cle, "   ").unwrap();
        assert!(charger(dossier.path()).is_empty());
    }

    #[test]
    fn une_note_trop_longue_est_coupee_et_une_fausse_cle_refusee() {
        let dossier = tempfile::tempdir().unwrap();
        noter(dossier.path(), "2026-12-10T21:30:05", &"é".repeat(NOTE_MAX + 50)).unwrap();
        assert_eq!(
            charger(dossier.path())["2026-12-10T21:30:05"].chars().count(),
            NOTE_MAX
        );
        for fausse in [
            "",
            "hier",
            "2026-12-10 21:30:05",
            "../../x",
            "2026-12-10T21:30:05\n",
        ] {
            assert!(noter(dossier.path(), fausse, "x").is_err(), "{fausse:?}");
        }
    }

    #[test]
    fn un_fichier_abime_ou_hostile_ne_donne_rien() {
        let dossier = tempfile::tempdir().unwrap();
        std::fs::write(
            dossier.path().join(FICHIER),
            r#"{"2026-12-10T21:30:05":"bonne\u0007note","pas une clé":"x"}"#,
        )
        .unwrap();
        let notes = charger(dossier.path());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes["2026-12-10T21:30:05"], "bonne note");
        std::fs::write(dossier.path().join(FICHIER), "pas du json").unwrap();
        assert!(charger(dossier.path()).is_empty());
    }
}
