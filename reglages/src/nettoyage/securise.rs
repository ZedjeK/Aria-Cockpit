//! Parcours et suppression de fichiers DANS un dossier autorisé, avec des garde-fous : jamais en dehors de la racine,
//! jamais à travers un lien (jonction, lien symbolique), jamais la racine elle-même. Un fichier en cours d'utilisation
//! est simplement ignoré. L'appli tourne en administrateur : un dossier de l'utilisateur peut avoir été piégé, donc
//! rien n'est suivi, et chaque fichier est revérifié juste avant d'être supprimé.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// `FILE_ATTRIBUTE_REPARSE_POINT` : un lien, une jonction.
const POINT_DE_REPRISE: u32 = 0x0000_0400;

/// Ce qu'un parcours a trouvé (mesuré) ou supprimé.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bilan {
    pub octets: u64,
    pub fichiers: u32,
    /// En cours d'utilisation, protégés ou illisibles.
    pub ignores: u32,
}

impl Bilan {
    #[must_use]
    pub fn plus(self, autre: Self) -> Self {
        Self {
            octets: self.octets.saturating_add(autre.octets),
            fichiers: self.fichiers.saturating_add(autre.fichiers),
            ignores: self.ignores.saturating_add(autre.ignores),
        }
    }
}

fn est_un_lien(metadonnees: &fs::Metadata) -> bool {
    metadonnees.file_attributes() & POINT_DE_REPRISE != 0
}

/// Le chemin est-il strictement à l'intérieur de la racine ? La racine elle-même : non.
#[must_use]
pub fn est_dedans(racine: &Path, chemin: &Path) -> bool {
    chemin != racine && chemin.starts_with(racine)
}

/// Racine acceptable pour un nettoyage : au moins deux niveaux sous le disque, et jamais un dossier vital
/// (Windows, profil, Program Files, ProgramData…) lui-même. `vitaux` vient de Windows, pas de l'environnement.
#[must_use]
pub fn racine_sure(racine: &Path, vitaux: &[PathBuf]) -> bool {
    let niveaux = racine
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    if niveaux < 2
        || racine
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    let propre = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let racine = propre(racine);
    !vitaux.iter().any(|v| propre(v) == racine)
}

/// La dernière fois que le fichier a été touché sur ce disque : la plus récente de sa création et de sa modification.
/// Un fichier extrait d'une archive garde sa date d'origine ; sa date de création, elle, est celle de son arrivée ici.
fn dernier_toucher(metadonnees: &fs::Metadata) -> Option<SystemTime> {
    let modifie = metadonnees.modified().ok();
    let cree = metadonnees.created().ok();
    match (modifie, cree) {
        (Some(m), Some(c)) => Some(m.max(c)),
        (m, c) => m.or(c),
    }
}

/// Mesure ce qu'un nettoyage prendrait : lecture seule, utile aussi pour `Windows.old`. `plus_vieux_que` : seuls les
/// fichiers ni créés ni modifiés depuis cette date comptent.
#[must_use]
pub fn mesurer(racine: &Path, plus_vieux_que: Option<SystemTime>) -> Bilan {
    parcourir(racine, plus_vieux_que, None)
}

/// Supprime les fichiers de `racine` (jamais elle-même), puis les dossiers qu'ils laissent vides. Rien si la racine
/// n'est pas sûre.
#[must_use]
pub fn supprimer(racine: &Path, plus_vieux_que: Option<SystemTime>, vitaux: &[PathBuf]) -> Bilan {
    if !racine_sure(racine, vitaux) {
        return Bilan::default();
    }
    parcourir(racine, plus_vieux_que, Some(vitaux))
}

fn parcourir(racine: &Path, plus_vieux_que: Option<SystemTime>, suppression: Option<&[PathBuf]>) -> Bilan {
    let supprimer = suppression.is_some();
    // La racine elle-même ne doit pas être un lien : ce qui y est lu ou supprimé serait ailleurs.
    let Ok(racine_reelle) = fs::symlink_metadata(racine).and_then(|m| {
        if est_un_lien(&m) || !m.is_dir() {
            Err(std::io::Error::other("pas un dossier"))
        } else {
            fs::canonicalize(racine)
        }
    }) else {
        return Bilan::default();
    };
    let mut bilan = Bilan::default();
    let mut a_voir = vec![racine.to_path_buf()];
    let mut visites: Vec<PathBuf> = Vec::new();
    while let Some(dossier) = a_voir.pop() {
        visites.push(dossier.clone());
        let Ok(entrees) = fs::read_dir(&dossier) else {
            bilan.ignores += 1;
            continue;
        };
        for entree in entrees {
            let Ok(entree) = entree else {
                bilan.ignores += 1;
                continue;
            };
            let chemin = entree.path();
            if !est_dedans(racine, &chemin) {
                bilan.ignores += 1;
                continue;
            }
            // Sans suivre les liens : un lien n'est ni mesuré, ni supprimé, ni parcouru.
            let Ok(metadonnees) = fs::symlink_metadata(&chemin) else {
                bilan.ignores += 1;
                continue;
            };
            if est_un_lien(&metadonnees) {
                continue;
            }
            if metadonnees.is_dir() {
                a_voir.push(chemin);
                continue;
            }
            if let Some(limite) = plus_vieux_que
                && dernier_toucher(&metadonnees).is_none_or(|t| t > limite)
            {
                continue;
            }
            if supprimer {
                if !est_toujours_dedans(&racine_reelle, &chemin) {
                    bilan.ignores += 1;
                    continue;
                }
                let mut droits = metadonnees.permissions();
                if droits.readonly() {
                    // Windows seulement : l'attribut « lecture seule » se retire, rien n'est ouvert à tous.
                    #[allow(clippy::permissions_set_readonly_false)]
                    droits.set_readonly(false);
                    let _ = fs::set_permissions(&chemin, droits);
                }
                if fs::remove_file(&chemin).is_err() {
                    // En cours d'utilisation ou protégé.
                    bilan.ignores += 1;
                    continue;
                }
            }
            bilan.octets = bilan.octets.saturating_add(metadonnees.len());
            bilan.fichiers += 1;
        }
    }
    if supprimer {
        // Les dossiers vidés, du plus profond au moins profond, jamais la racine.
        visites.sort_by_key(|d| std::cmp::Reverse(d.as_os_str().len()));
        for dossier in visites.iter().filter(|d| est_dedans(racine, d)) {
            // `remove_dir` refuse un dossier qui n'est pas vide : rien à vérifier de plus.
            let _ = fs::remove_dir(dossier);
        }
    }
    bilan
}

/// Juste avant de supprimer : le fichier est-il toujours dans la racine une fois tous les liens résolus ? Un dossier
/// remplacé par une jonction entre le parcours et la suppression ferait sortir le chemin de la racine.
fn est_toujours_dedans(racine_reelle: &Path, fichier: &Path) -> bool {
    fs::canonicalize(fichier).is_ok_and(|reel| est_dedans(racine_reelle, &reel))
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::process::Command;
    use std::time::Duration;

    use super::*;

    fn ecrire(chemin: &Path, octets: usize) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, vec![b'x'; octets]).unwrap();
    }

    /// Un fichier ouvert comme le fait un programme qui s'en sert : lecture partagée, suppression refusée.
    fn fichier_verrouille(chemin: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        const PARTAGE_LECTURE: u32 = 1;
        File::options()
            .read(true)
            .share_mode(PARTAGE_LECTURE)
            .open(chemin)
            .unwrap()
    }

    /// Un dossier de travail de la forme d'un vrai dossier de nettoyage : deux niveaux au moins sous le disque.
    fn racine() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().join("Temp");
        fs::create_dir_all(&r).unwrap();
        (t, r)
    }

    #[test]
    fn mesurer_ne_supprime_rien_et_supprimer_vide_sans_toucher_la_racine() {
        let (_t, r) = racine();
        ecrire(&r.join("a.tmp"), 100);
        ecrire(&r.join("sous").join("profond").join("b.tmp"), 50);
        assert_eq!(
            mesurer(&r, None),
            Bilan {
                octets: 150,
                fichiers: 2,
                ignores: 0
            }
        );
        assert!(r.join("a.tmp").exists());
        assert_eq!(
            supprimer(&r, None, &[]),
            Bilan {
                octets: 150,
                fichiers: 2,
                ignores: 0
            }
        );
        assert!(r.exists(), "la racine reste");
        assert_eq!(
            fs::read_dir(&r).unwrap().count(),
            0,
            "les dossiers vidés partent aussi"
        );
    }

    #[test]
    fn seuls_les_fichiers_assez_vieux_partent() {
        use std::fs::FileTimes;
        use std::os::windows::fs::FileTimesExt;

        let (_t, r) = racine();
        let il_y_a_un_mois = SystemTime::now() - Duration::from_secs(30 * 86_400);
        ecrire(&r.join("vieux.tmp"), 10);
        ecrire(&r.join("extrait.tmp"), 10);
        ecrire(&r.join("neuf.tmp"), 10);
        let ouvrir = |nom: &str| File::options().write(true).open(r.join(nom)).unwrap();
        // Ancien partout : il part.
        ouvrir("vieux.tmp")
            .set_times(
                FileTimes::new()
                    .set_modified(il_y_a_un_mois)
                    .set_created(il_y_a_un_mois),
            )
            .unwrap();
        // Extrait d'une archive : modifié il y a un mois mais arrivé aujourd'hui, donc récent.
        ouvrir("extrait.tmp")
            .set_times(FileTimes::new().set_modified(il_y_a_un_mois))
            .unwrap();
        let limite = SystemTime::now() - Duration::from_secs(7 * 86_400);
        assert_eq!(mesurer(&r, Some(limite)).fichiers, 1);
        assert_eq!(supprimer(&r, Some(limite), &[]).fichiers, 1);
        assert!(!r.join("vieux.tmp").exists());
        assert!(r.join("extrait.tmp").exists() && r.join("neuf.tmp").exists());
        // Sans limite d'âge, tout part.
        assert_eq!(supprimer(&r, None, &[]).fichiers, 2);
    }

    #[test]
    fn un_fichier_en_lecture_seule_est_supprime_et_un_fichier_ouvert_est_ignore() {
        let (_t, r) = racine();
        ecrire(&r.join("protege.tmp"), 5);
        let mut droits = fs::metadata(r.join("protege.tmp")).unwrap().permissions();
        droits.set_readonly(true);
        fs::set_permissions(r.join("protege.tmp"), droits).unwrap();
        ecrire(&r.join("ouvert.tmp"), 5);
        // Windows refuse de supprimer un fichier ouvert sans partage de suppression (Rust le partage par défaut).
        let _ouvert = fichier_verrouille(&r.join("ouvert.tmp"));
        let bilan = supprimer(&r, None, &[]);
        assert_eq!((bilan.fichiers, bilan.ignores), (1, 1), "{bilan:?}");
        assert!(!r.join("protege.tmp").exists());
        assert!(r.join("ouvert.tmp").exists());
    }

    #[test]
    fn une_jonction_n_est_ni_suivie_ni_supprimee() {
        let (_t, r) = racine();
        let dehors = tempfile::tempdir().unwrap();
        ecrire(&dehors.path().join("precieux.txt"), 7);
        let lien = r.join("piege");
        let fait = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&lien)
            .arg(dehors.path())
            .output()
            .is_ok_and(|s| s.status.success());
        assert!(fait, "la jonction n'a pas pu être créée pour l'essai");
        ecrire(&r.join("ordinaire.tmp"), 3);
        assert_eq!(mesurer(&r, None).fichiers, 1);
        assert_eq!(supprimer(&r, None, &[]).fichiers, 1);
        assert!(
            dehors.path().join("precieux.txt").exists(),
            "ce qui est derrière un lien n'est pas touché"
        );
        // Une racine qui est elle-même une jonction ne se parcourt pas.
        assert_eq!(supprimer(&lien, None, &[]), Bilan::default());
        assert_eq!(mesurer(&lien, None), Bilan::default());
        assert!(dehors.path().join("precieux.txt").exists());
        let _ = fs::remove_dir(&lien);
    }

    #[test]
    fn les_racines_dangereuses_sont_refusees() {
        let vitaux = [
            PathBuf::from(r"C:\Windows"),
            PathBuf::from(r"C:\Users\moi\AppData\Local"),
        ];
        for dangereuse in [
            r"C:\",
            r"C:\Windows",
            r"c:\windows\",
            r"C:\Users\moi\AppData\Local",
            r"C:\Users",
        ] {
            assert!(!racine_sure(Path::new(dangereuse), &vitaux), "{dangereuse}");
        }
        assert!(!racine_sure(Path::new(r"C:\Users\moi\..\..\Windows"), &vitaux));
        assert!(racine_sure(Path::new(r"C:\Windows\Temp"), &vitaux));
        assert!(racine_sure(
            Path::new(r"C:\Users\moi\AppData\Local\Temp"),
            &vitaux
        ));
        // Et la suppression ne fait rien sur une racine refusée.
        let (_t, r) = racine();
        ecrire(&r.join("a.tmp"), 1);
        assert_eq!(supprimer(&r, None, std::slice::from_ref(&r)), Bilan::default());
        assert!(r.join("a.tmp").exists());
    }

    #[test]
    fn dedans_exclut_la_racine_et_les_voisins() {
        let racine = Path::new(r"C:\Windows\Temp");
        assert!(est_dedans(racine, Path::new(r"C:\Windows\Temp\x\y.tmp")));
        assert!(!est_dedans(racine, racine));
        assert!(!est_dedans(racine, Path::new(r"C:\Windows\Temporaire\x.tmp")));
        assert!(!est_dedans(racine, Path::new(r"C:\Windows\x.tmp")));
    }
}
