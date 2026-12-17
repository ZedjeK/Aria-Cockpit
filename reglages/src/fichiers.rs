//! Lire et écrire dans le dossier de données quand l'appli tourne en administrateur : tout programme de l'utilisateur
//! peut y préparer un lien ou une jonction. Rien n'est suivi, rien n'est remplacé.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// `FILE_FLAG_OPEN_REPARSE_POINT` : ouvre le lien lui-même, jamais sa cible.
#[cfg(windows)]
const SANS_SUIVRE_LES_LIENS: u32 = 0x0020_0000;

fn sans_suivre(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(SANS_SUIVRE_LES_LIENS);
    }
    options
}

/// La longueur d'une ligne de journal, en caractères : ce qu'on y écrit peut venir d'un fichier modifiable.
const LIGNE_MAX: usize = 500;

fn est_un_lien(chemin: &Path) -> bool {
    fs::symlink_metadata(chemin).is_ok_and(|m| m.file_type().is_symlink())
}

/// Écrit un fichier neuf dans `dossier`, créé au besoin.
///
/// # Errors
/// Le dossier est un lien, le fichier existe déjà, ou l'écriture échoue.
pub fn ecrire_neuf(dossier: &Path, nom: &str, contenu: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dossier).map_err(|e| format!("Création de {} impossible : {e}", dossier.display()))?;
    if est_un_lien(dossier) {
        return Err(format!("{} est un lien : rien n'a été écrit.", dossier.display()));
    }
    let chemin = dossier.join(nom);
    sans_suivre(OpenOptions::new().write(true).create_new(true))
        .open(&chemin)
        .and_then(|mut f: File| f.write_all(contenu).and_then(|()| f.sync_all()))
        .map_err(|e| format!("Écriture de {} impossible : {e}", chemin.display()))?;
    Ok(chemin)
}

/// Remplace un fichier de `dossier` : écrit à côté, puis renommé par-dessus. Un lien à sa place est remplacé, pas suivi.
///
/// # Errors
/// Le dossier est un lien, ou l'écriture échoue.
pub fn reecrire(dossier: &Path, nom: &str, contenu: &[u8]) -> Result<PathBuf, String> {
    let provisoire = format!("{nom}.nouveau");
    let _ = effacer(dossier, &provisoire);
    let ecrit = ecrire_neuf(dossier, &provisoire, contenu)?;
    let chemin = dossier.join(nom);
    fs::rename(&ecrit, &chemin).map_err(|e| format!("Écriture de {} impossible : {e}", chemin.display()))?;
    Ok(chemin)
}

/// Vrai si le fichier ouvert porte aussi un nom ailleurs (lien physique), ou si Windows ne peut pas le dire.
#[cfg(windows)]
#[allow(unsafe_code)]
fn a_plusieurs_noms(fichier: &File) -> bool {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    let mut infos = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY : la poignée reste ouverte le temps de l'appel ; un seul pointeur de sortie, vers une valeur locale.
    let lu = unsafe { GetFileInformationByHandle(HANDLE(fichier.as_raw_handle()), &raw mut infos) };
    lu.is_err() || infos.nNumberOfLinks > 1
}

#[cfg(not(windows))]
fn a_plusieurs_noms(_fichier: &File) -> bool {
    false
}

/// Ajoute une ligne à un journal de `dossier` ; les caractères de contrôle deviennent des espaces et une ligne trop
/// longue est coupée.
///
/// # Errors
/// Le dossier ou le fichier est un lien, le fichier porte un autre nom ailleurs, ou l'écriture échoue.
pub fn ajouter(dossier: &Path, nom: &str, ligne: &str) -> Result<(), String> {
    fs::create_dir_all(dossier).map_err(|e| format!("Création de {} impossible : {e}", dossier.display()))?;
    let chemin = dossier.join(nom);
    if est_un_lien(dossier) || est_un_lien(&chemin) {
        return Err(format!("{} est un lien : rien n'a été écrit.", chemin.display()));
    }
    let echec = |e: std::io::Error| format!("Écriture de {} impossible : {e}", chemin.display());
    let mut fichier: File = sans_suivre(OpenOptions::new().append(true).create(true))
        .open(&chemin)
        .map_err(echec)?;
    if a_plusieurs_noms(&fichier) {
        return Err(format!(
            "{} porte un autre nom ailleurs : rien n'a été écrit.",
            chemin.display()
        ));
    }
    let ligne: String = ligne
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LIGNE_MAX)
        .collect();
    writeln!(fichier, "{ligne}").map_err(echec)
}

/// Efface un fichier de `dossier` ; un lien est retiré, jamais sa cible.
///
/// # Errors
/// Le dossier est un lien, ou le fichier résiste.
pub fn effacer(dossier: &Path, nom: &str) -> Result<(), String> {
    let chemin = dossier.join(nom);
    if est_un_lien(dossier) {
        return Err(format!(
            "{} est un lien : rien n'a été effacé.",
            dossier.display()
        ));
    }
    fs::remove_file(&chemin).map_err(|e| format!("Suppression de {} impossible : {e}", chemin.display()))
}

/// Lit un fichier de `dossier`, de `maximum` octets au plus.
///
/// # Errors
/// Lien, fichier trop gros ou illisible.
pub fn lire_borne(dossier: &Path, nom: &str, maximum: u64) -> Result<String, String> {
    let chemin = dossier.join(nom);
    if est_un_lien(dossier) || est_un_lien(&chemin) {
        return Err(format!("{} est un lien : non lu.", chemin.display()));
    }
    let mut texte = String::new();
    sans_suivre(OpenOptions::new().read(true))
        .open(&chemin)
        .and_then(|f| f.take(maximum.saturating_add(1)).read_to_string(&mut texte))
        .map_err(|e| format!("Lecture de {} impossible : {e}", chemin.display()))?;
    if texte.len() as u64 > maximum {
        return Err(format!("{} est trop gros : non lu.", chemin.display()));
    }
    Ok(texte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_fichier_neuf_ne_remplace_rien_et_la_lecture_est_bornee() {
        let racine = tempfile::tempdir().unwrap();
        let dossier = racine.path().join("Sauvegardes");
        ecrire_neuf(&dossier, "a.json", b"un").unwrap();
        assert!(ecrire_neuf(&dossier, "a.json", b"deux").is_err());
        assert_eq!(lire_borne(&dossier, "a.json", 10).unwrap(), "un");
        assert!(lire_borne(&dossier, "a.json", 1).is_err());
        assert!(lire_borne(&dossier, "absent", 10).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn un_journal_qui_porte_un_autre_nom_ailleurs_n_est_pas_complete() {
        let racine = tempfile::tempdir().unwrap();
        let ailleurs = racine.path().join("ailleurs.txt");
        std::fs::write(&ailleurs, "intact").unwrap();
        std::fs::hard_link(&ailleurs, racine.path().join("journal.log")).unwrap();
        assert!(ajouter(racine.path(), "journal.log", "ligne").is_err());
        assert_eq!(std::fs::read_to_string(&ailleurs).unwrap(), "intact");
    }

    #[test]
    fn une_ligne_de_journal_reste_une_ligne_et_reste_courte() {
        let racine = tempfile::tempdir().unwrap();
        let texte = format!("carte\r\nsuite\t{}", "a".repeat(2000));
        ajouter(racine.path(), "journal.log", &texte).unwrap();
        let lu = std::fs::read_to_string(racine.path().join("journal.log")).unwrap();
        assert_eq!(lu.lines().count(), 1);
        assert!(lu.starts_with("carte  suite a"), "{lu}");
        assert!(lu.trim_end().chars().count() <= LIGNE_MAX);
    }

    #[cfg(windows)]
    #[test]
    fn une_jonction_a_la_place_du_dossier_est_refusee() {
        let racine = tempfile::tempdir().unwrap();
        let ailleurs = tempfile::tempdir().unwrap();
        let jonction = racine.path().join("Sauvegardes");
        // Une jonction se crée sans droits particuliers, contrairement à un lien symbolique.
        let cree = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&jonction)
            .arg(ailleurs.path())
            .output()
            .unwrap();
        assert!(cree.status.success());
        assert!(ecrire_neuf(&jonction, "a.json", b"un").is_err_and(|e| e.contains("est un lien")));
        assert!(lire_borne(&jonction, "a.json", 10).is_err());
        assert!(!ailleurs.path().join("a.json").exists());
    }
}
