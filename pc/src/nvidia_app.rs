//! L'overclock de NVIDIA App : NVIDIA n'en publie aucune interface, on lit sa base de réglages pour prévenir avant de
//! mesurer. Rien n'y est jamais écrit : c'est la personne qui le désactive.

use std::path::PathBuf;

/// Ce que la base de NVIDIA App dit de son overclock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reglage {
    pub automatique: bool,
    pub scan_en_fond: bool,
    /// Gain moyen de la courbe trouvée par le scan et gardée pour être reposée.
    pub courbe_mhz: Option<i64>,
}

impl Reglage {
    /// « Overclock automatique activé, courbe enregistrée par le scan (+95 MHz en moyenne) » ; `None` si rien n'est actif.
    #[must_use]
    pub fn decrire(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.automatique {
            parts.push("overclock automatique activé".to_owned());
        }
        if self.scan_en_fond {
            parts.push("scan en arrière-plan activé".to_owned());
        }
        if let Some(mhz) = self.courbe_mhz {
            parts.push(format!("courbe enregistrée par le scan ({mhz:+} MHz en moyenne)"));
        }
        let texte = parts.join(", ");
        let mut lettres = texte.chars();
        let premiere = lettres.next()?;
        Some(premiere.to_uppercase().chain(lettres).collect())
    }
}

fn base() -> Option<PathBuf> {
    Some(crate::inventaire::donnees_communes()?.join(r"NVIDIA Corporation\nvtopps\nvtopps.db3"))
}

/// NVIDIA App à son emplacement habituel.
#[must_use]
pub fn appli() -> Option<PathBuf> {
    let chemin = crate::inventaire::programmes()?.join(r"NVIDIA Corporation\NVIDIA App\CEF\NVIDIA App.exe");
    chemin.is_file().then_some(chemin)
}

/// L'overclock réglé dans NVIDIA App ; `Ok(None)` sans NVIDIA App.
///
/// # Errors
/// La base ne se lit pas (format changé, accès refusé).
#[cfg(windows)]
pub fn lire() -> Result<Option<Reglage>, String> {
    match base().filter(|b| b.is_file()) {
        Some(chemin) => sqlite::lire(&chemin).map(Some),
        None => Ok(None),
    }
}

#[cfg(windows)]
mod sqlite {
    //! Lecture par `winsqlite3.dll`, le `SQLite` livré avec Windows : aucune bibliothèque à ajouter. La base s'ouvre
    //! « immuable » : ni verrou ni fichier créé à côté, le service de NVIDIA n'est pas gêné.

    // Tout ce module appelle SQLite : l'exception `unsafe` vaut pour lui entier, chaque bloc dit ce qui le rend sûr.
    #![allow(unsafe_code)]

    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;

    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{PCSTR, w};

    use super::Reglage;

    const LECTURE_SEULE: c_int = 0x1;
    const ADRESSE: c_int = 0x40;
    const BIEN: c_int = 0;
    const LIGNE: c_int = 100;
    const FINI: c_int = 101;
    const VIDE: c_int = 5;

    type Base = *mut c_void;
    type Requete = *mut c_void;

    struct Sqlite {
        ouvrir: unsafe extern "system" fn(*const c_char, *mut Base, c_int, *const c_char) -> c_int,
        preparer:
            unsafe extern "system" fn(Base, *const c_char, c_int, *mut Requete, *mut *const c_char) -> c_int,
        avancer: unsafe extern "system" fn(Requete) -> c_int,
        genre: unsafe extern "system" fn(Requete, c_int) -> c_int,
        entier: unsafe extern "system" fn(Requete, c_int) -> i64,
        finir: unsafe extern "system" fn(Requete) -> c_int,
        fermer: unsafe extern "system" fn(Base) -> c_int,
    }

    impl Sqlite {
        fn charger() -> Option<Self> {
            // SAFETY : nom constant, recherche limitée à System32 ; la bibliothèque reste chargée jusqu'à la fin du
            // processus.
            let module =
                unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
            macro_rules! fonction {
                ($nom:literal as $type:ty) => {{
                    // SAFETY : nom terminé par un zéro, module chargé ci-dessus.
                    let adresse = unsafe { GetProcAddress(module, PCSTR(concat!($nom, "\0").as_ptr())) }?;
                    // SAFETY : la signature est celle que SQLite documente pour ce nom.
                    unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $type>(adresse) }
                }};
            }
            type Ouvrir = unsafe extern "system" fn(*const c_char, *mut Base, c_int, *const c_char) -> c_int;
            type Preparer = unsafe extern "system" fn(
                Base,
                *const c_char,
                c_int,
                *mut Requete,
                *mut *const c_char,
            ) -> c_int;
            type Avancer = unsafe extern "system" fn(Requete) -> c_int;
            type Genre = unsafe extern "system" fn(Requete, c_int) -> c_int;
            type Entier = unsafe extern "system" fn(Requete, c_int) -> i64;
            type Fermer = unsafe extern "system" fn(Base) -> c_int;
            Some(Self {
                ouvrir: fonction!("sqlite3_open_v2" as Ouvrir),
                preparer: fonction!("sqlite3_prepare_v2" as Preparer),
                avancer: fonction!("sqlite3_step" as Avancer),
                genre: fonction!("sqlite3_column_type" as Genre),
                entier: fonction!("sqlite3_column_int64" as Entier),
                finir: fonction!("sqlite3_finalize" as Avancer),
                fermer: fonction!("sqlite3_close_v2" as Fermer),
            })
        }

        /// La première ligne d'une requête, colonne par colonne ; `Ok(None)` sans ligne.
        fn ligne(
            &self,
            base: Base,
            requete: &CStr,
            colonnes: c_int,
        ) -> Result<Option<Vec<Option<i64>>>, String> {
            let mut preparee: Requete = std::ptr::null_mut();
            // SAFETY : base ouverte, texte terminé par un zéro, sortie locale.
            let etat = unsafe {
                (self.preparer)(
                    base,
                    requete.as_ptr(),
                    -1,
                    &raw mut preparee,
                    std::ptr::null_mut(),
                )
            };
            if etat != BIEN {
                return Err("format inattendu".to_owned());
            }
            // SAFETY : requête préparée.
            let ligne = match unsafe { (self.avancer)(preparee) } {
                FINI => Ok(None),
                LIGNE => Ok(Some(
                    (0..colonnes)
                        .map(|i| {
                            // SAFETY : requête sur une ligne, colonne demandée par le texte.
                            let vide = unsafe { (self.genre)(preparee, i) } == VIDE;
                            // SAFETY : même requête, même colonne.
                            (!vide).then(|| unsafe { (self.entier)(preparee, i) })
                        })
                        .collect(),
                )),
                _ => Err("lecture interrompue".to_owned()),
            };
            // SAFETY : requête préparée, libérée une seule fois.
            unsafe { (self.finir)(preparee) };
            ligne
        }
    }

    /// « file:///C:/… ?immutable=1 », les caractères d'adresse échappés.
    fn adresse(chemin: &Path) -> Option<CString> {
        let chemin = chemin
            .to_str()?
            .replace('%', "%25")
            .replace('?', "%3f")
            .replace('#', "%23");
        CString::new(format!("file:///{}?immutable=1", chemin.replace('\\', "/"))).ok()
    }

    pub(super) fn lire(chemin: &Path) -> Result<Reglage, String> {
        let sqlite = Sqlite::charger().ok_or("SQLite de Windows introuvable")?;
        let adresse = adresse(chemin).ok_or("chemin illisible")?;
        let mut base: Base = std::ptr::null_mut();
        // SAFETY : texte terminé par un zéro, sortie locale.
        let etat = unsafe {
            (sqlite.ouvrir)(
                adresse.as_ptr(),
                &raw mut base,
                LECTURE_SEULE | ADRESSE,
                std::ptr::null(),
            )
        };
        let reglage = if etat == BIEN {
            lire_la_base(&sqlite, base)
        } else {
            Err("base illisible".to_owned())
        };
        // SAFETY : SQLite rend une connexion même en cas d'échec : elle se ferme dans les deux cas.
        unsafe { (sqlite.fermer)(base) };
        reglage
    }

    fn lire_la_base(sqlite: &Sqlite, base: Base) -> Result<Reglage, String> {
        // Tables vides : max() rend vide, compté comme désactivé.
        let reglages = sqlite.ligne(
            base,
            c"SELECT max(backgroundScanEnabled), max(grdOcEnabled) FROM ocScannerSettings",
            2,
        )?;
        let courbe = sqlite.ligne(
            base,
            c"SELECT averageOverlockMhz FROM ocScannerResults WHERE autoPersist = 1 AND stable = 1 \
              ORDER BY time DESC LIMIT 1",
            1,
        )?;
        let actif = |rang: usize| {
            reglages
                .as_ref()
                .and_then(|l| l.get(rang).copied().flatten())
                .is_some_and(|v| v > 0)
        };
        Ok(Reglage {
            scan_en_fond: actif(0),
            automatique: actif(1),
            courbe_mhz: courbe.and_then(|l| l.first().copied().flatten()),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn l_adresse_echappe_ce_qui_en_serait_une_commande() {
            let texte = adresse(Path::new(r"C:\a b\x?y#%.db3")).unwrap_or_default();
            assert_eq!(texte.to_str(), Ok("file:///C:/a b/x%3fy%23%25.db3?immutable=1"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_description_ne_dit_que_ce_qui_est_actif() {
        assert_eq!(Reglage::default().decrire(), None);
        let actif = Reglage {
            automatique: true,
            scan_en_fond: false,
            courbe_mhz: Some(95),
        };
        assert_eq!(
            actif.decrire().as_deref(),
            Some("Overclock automatique activé, courbe enregistrée par le scan (+95 MHz en moyenne)")
        );
    }

    /// Sur ce PC : la base se lit, ou NVIDIA App est absente.
    #[cfg(windows)]
    #[test]
    #[ignore = "lit la base de NVIDIA App de ce PC"]
    fn la_base_de_ce_pc_se_lit() {
        let lu = lire();
        println!("{lu:?}");
        assert!(lu.is_ok());
    }
}
