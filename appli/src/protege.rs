//! Ce que la page « Espace disque » refuse de mettre à la corbeille : Windows et ses programmes, les profils, les données
//! des applis Aria. Les dossiers se demandent à Windows, jamais à l'environnement, qu'un autre programme peut changer.
//!
//! Une seule question, [`Zones::raison`], posée sur le vrai chemin d'un élément : ses liens suivis, ses noms courts
//! remplacés. L'espace disque la pose à l'aperçu, puis de nouveau juste avant d'agir.

use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_ProgramData,
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Public, FOLDERID_RoamingAppData,
    FOLDERID_SkyDrive, FOLDERID_UserProfiles, FOLDERID_Videos, FOLDERID_Windows, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::GUID;

const DISQUE: &str = "c'est un disque entier";
const RACINE: &str = "Windows s'en sert, à la racine du disque";
const SYSTEME: &str = "c'est un dossier de Windows";
const PROGRAMMES: &str = "c'est un dossier de programmes : désinstalle plutôt l'application";
const PROFIL: &str = "Windows a besoin de ce dossier de ton compte ; tu peux choisir ce qu'il contient";
const REGISTRE: &str = "Windows y garde les réglages de ton compte";
const AUTRE_COMPTE: &str = "c'est le dossier d'un autre compte";
const ARIA: &str = "une appli Aria y garde tes données";
const CONTIENT: &str = "il contient un dossier protégé ; ouvre-le et choisis ce qu'il contient";

/// À la racine de n'importe quel disque : protégés avec leur contenu, comme tout ce qui commence par « $ ».
const NOMS_A_LA_RACINE: [&str; 16] = [
    "boot",
    "bootmgr",
    "bootnxt",
    "boottel.dat",
    "config.msi",
    "documents and settings",
    "dumpstack.log",
    "dumpstack.log.tmp",
    "efi",
    "hiberfil.sys",
    "pagefile.sys",
    "recovery",
    "swapfile.sys",
    "system volume information",
    "windowsapps",
    "wpsystem",
];

/// Un chemin, morceau par morceau et en minuscules : Windows ne distingue pas les majuscules.
type Morceaux = Vec<String>;

fn morceaux(chemin: &Path) -> Morceaux {
    chemin
        .components()
        .map(|m| m.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// Les zones protégées de ce PC.
#[derive(Debug, Default)]
pub struct Zones {
    /// Protégées avec tout leur contenu.
    entieres: Vec<(Morceaux, &'static str)>,
    /// Protégées elles-mêmes : leur contenu se choisit.
    seules: Vec<(Morceaux, &'static str)>,
    /// Le dossier des profils (`C:\Users`).
    profils: Morceaux,
    /// Les profils dont le contenu se choisit : celui de la personne et le dossier public.
    ouverts: Vec<Morceaux>,
    /// Le profil de la personne.
    profil: Morceaux,
}

impl Zones {
    /// Les zones de ce PC, demandées à Windows. `donnees` : le dossier de données de l'appli.
    ///
    /// # Errors
    /// Windows ne dit pas où sont ses dossiers : rien ne peut alors partir sans risque.
    pub fn du_pc(donnees: &Path) -> Result<Self, String> {
        let exige = |id: &GUID| {
            dossier_connu(id).ok_or_else(|| "Windows ne dit pas où sont ses dossiers protégés.".to_owned())
        };
        let profil = exige(&FOLDERID_Profile)?;
        let public = dossier_connu(&FOLDERID_Public);
        let (locales, itinerantes) = (exige(&FOLDERID_LocalAppData)?, exige(&FOLDERID_RoamingAppData)?);
        let mut entieres = vec![
            (exige(&FOLDERID_Windows)?, SYSTEME),
            (exige(&FOLDERID_ProgramFiles)?, PROGRAMMES),
            (exige(&FOLDERID_ProgramData)?, SYSTEME),
            (locales.join(r"Microsoft\Windows"), SYSTEME),
            (itinerantes.join(r"Microsoft\Windows"), SYSTEME),
        ];
        entieres.extend(dossier_connu(&FOLDERID_ProgramFilesX86).map(|d| (d, PROGRAMMES)));
        entieres.extend(fs::canonicalize(donnees).ok().map(|d| (d, ARIA)));
        entieres.extend(
            std::env::current_exe()
                .and_then(fs::canonicalize)
                .ok()
                .map(|exe| (exe, ARIA)),
        );
        let mut seules = vec![locales, itinerantes, profil.clone()];
        seules.extend(public.clone());
        seules.extend(
            [
                &FOLDERID_LocalAppDataLow,
                &FOLDERID_Desktop,
                &FOLDERID_Documents,
                &FOLDERID_Downloads,
                &FOLDERID_Music,
                &FOLDERID_Pictures,
                &FOLDERID_Videos,
                &FOLDERID_SkyDrive,
            ]
            .into_iter()
            .filter_map(dossier_connu),
        );
        Ok(Self::de(
            &entieres,
            &seules,
            &exige(&FOLDERID_UserProfiles)?,
            &profil,
            public.as_deref(),
        ))
    }

    fn de(
        entieres: &[(PathBuf, &'static str)],
        seules: &[PathBuf],
        profils: &Path,
        profil: &Path,
        public: Option<&Path>,
    ) -> Self {
        let mut seules: Vec<_> = seules.iter().map(|d| (morceaux(d), PROFIL)).collect();
        seules.push((morceaux(profils), SYSTEME));
        Self {
            entieres: entieres
                .iter()
                .map(|(d, raison)| (morceaux(d), *raison))
                .collect(),
            seules,
            profils: morceaux(profils),
            ouverts: [Some(profil), public]
                .into_iter()
                .flatten()
                .map(morceaux)
                .collect(),
            profil: morceaux(profil),
        }
    }

    /// Pourquoi cet élément ne part pas, ou rien s'il le peut. `chemin` est son vrai chemin, tel que le rend
    /// `fs::canonicalize`.
    #[must_use]
    pub fn raison(&self, chemin: &Path) -> Option<&'static str> {
        let vise = morceaux(chemin);
        let premier = chemin.components().find_map(|m| match m {
            Component::Normal(nom) => Some(nom.to_string_lossy().to_lowercase()),
            _ => None,
        });
        let Some(premier) = premier else {
            return Some(DISQUE);
        };
        if premier.starts_with('$') || NOMS_A_LA_RACINE.contains(&premier.as_str()) {
            return Some(RACINE);
        }
        if let Some((_, raison)) = self.entieres.iter().find(|(zone, _)| vise.starts_with(zone)) {
            return Some(raison);
        }
        if let Some((_, raison)) = self.seules.iter().find(|(zone, _)| vise == *zone) {
            return Some(raison);
        }
        let zones = self.entieres.iter().chain(&self.seules);
        if zones.into_iter().any(|(zone, _)| zone.starts_with(&vise)) {
            return Some(CONTIENT);
        }
        if let Some(nom) = sous(&vise, &self.profil) {
            if nom == ".aria" || nom.starts_with(".aria-") {
                return Some(ARIA);
            }
            if nom.starts_with("ntuser") {
                return Some(REGISTRE);
            }
        }
        if sous(&vise, &self.profils).is_some() && !self.ouverts.iter().any(|p| vise.starts_with(p)) {
            return Some(AUTRE_COMPTE);
        }
        None
    }
}

/// Le premier morceau de `vise` au-dessous de `zone`, s'il est dedans.
fn sous<'a>(vise: &'a Morceaux, zone: &Morceaux) -> Option<&'a str> {
    vise.strip_prefix(zone.as_slice())?.first().map(String::as_str)
}

/// Le vrai chemin d'un dossier que Windows connaît ; rien s'il n'existe pas sur ce PC.
#[allow(unsafe_code)]
fn dossier_connu(identifiant: &GUID) -> Option<PathBuf> {
    // SAFETY : l'identifiant vit pendant l'appel ; Windows alloue le chemin qu'il rend, fini par un zéro.
    let chemin = unsafe { SHGetKnownFolderPath(identifiant, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY : le texte rendu par l'appel réussi est lu et copié avant d'être libéré, une seule fois.
    let copie = unsafe {
        let copie = OsString::from_wide(chemin.as_wide());
        CoTaskMemFree(Some(chemin.0.cast_const().cast()));
        copie
    };
    fs::canonicalize(copie).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zones() -> Zones {
        let chemin = |c: &str| PathBuf::from(c);
        Zones::de(
            &[
                (chemin(r"\\?\C:\Windows"), SYSTEME),
                (chemin(r"\\?\C:\Program Files"), PROGRAMMES),
                (
                    chemin(r"\\?\C:\Users\Zoé\AppData\Local\Microsoft\Windows"),
                    SYSTEME,
                ),
            ],
            &[
                chemin(r"\\?\C:\Users\Zoé"),
                chemin(r"\\?\C:\Users\Zoé\AppData\Local"),
                chemin(r"\\?\C:\Users\Public"),
                chemin(r"\\?\D:\Perso\Documents"),
            ],
            Path::new(r"\\?\C:\Users"),
            Path::new(r"\\?\C:\Users\Zoé"),
            Some(Path::new(r"\\?\C:\Users\Public")),
        )
    }

    #[test]
    fn windows_les_programmes_et_les_profils_sont_refuses() {
        let zones = zones();
        for (chemin, attendue) in [
            (r"\\?\C:\", DISQUE),
            (r"\\?\C:\Windows", SYSTEME),
            (r"\\?\c:\WINDOWS\System32\drivers\etc\hosts", SYSTEME),
            (r"\\?\C:\Program Files\Jeu\jeu.exe", PROGRAMMES),
            (r"\\?\C:\Users", SYSTEME),
            (r"\\?\C:\Users\ZOÉ", PROFIL),
            (r"\\?\C:\Users\Zoé\AppData\Local", PROFIL),
            (r"\\?\C:\Users\Zoé\AppData", CONTIENT),
            (r"\\?\C:\Users\Zoé\AppData\Local\Microsoft", CONTIENT),
            (r"\\?\C:\Users\Zoé\NTUSER.DAT", REGISTRE),
            (r"\\?\C:\Users\Zoé\ntuser.dat.LOG1", REGISTRE),
            (r"\\?\C:\Users\Public", PROFIL),
            (r"\\?\C:\Users\Paul", AUTRE_COMPTE),
            (r"\\?\C:\Users\Paul\Documents\lettre.docx", AUTRE_COMPTE),
            // Un nom qui commence comme le sien n'est pas le sien.
            (r"\\?\C:\Users\Zoé.PC\notes.txt", AUTRE_COMPTE),
            (r"\\?\C:\Users\Zoé\.Aria", ARIA),
            (r"\\?\C:\Users\Zoé\.aria-cockpit\reglages.json", ARIA),
            (r"\\?\D:\Perso", CONTIENT),
            (r"\\?\D:\Perso\Documents", PROFIL),
        ] {
            assert_eq!(zones.raison(Path::new(chemin)), Some(attendue), "{chemin}");
        }
    }

    #[test]
    fn la_racine_de_chaque_disque_garde_ce_dont_windows_se_sert() {
        let zones = zones();
        for nom in [
            "pagefile.sys",
            "Recovery",
            r"EFI\Microsoft",
            "$Recycle.Bin",
            r"$WinREAgent\x",
            r"System Volume Information\a",
        ] {
            for disque in ["C", "E"] {
                let chemin = PathBuf::from(format!(r"\\?\{disque}:\{nom}"));
                assert_eq!(zones.raison(&chemin), Some(RACINE), "{}", chemin.display());
            }
            // Ailleurs qu'à la racine, ce sont des noms comme les autres.
            assert_eq!(zones.raison(&Path::new(r"\\?\E:\copie").join(nom)), None, "{nom}");
        }
    }

    #[test]
    fn les_fichiers_de_la_personne_peuvent_partir() {
        let zones = zones();
        for chemin in [
            r"\\?\C:\Users\Zoé\Downloads\film.mkv",
            r"\\?\C:\Users\Zoé\AppData\Local\Jeu",
            r"\\?\C:\Users\Zoé\.ariane",
            r"\\?\C:\Users\Public\Videos\vacances.mp4",
            r"\\?\D:\Perso\Documents\lettre.docx",
            r"\\?\C:\Windows.old",
            r"\\?\C:\Jeux",
        ] {
            assert_eq!(zones.raison(Path::new(chemin)), None, "{chemin}");
        }
    }

    #[test]
    fn les_zones_de_ce_pc_viennent_de_windows() {
        let donnees = tempfile::tempdir().unwrap();
        let zones = Zones::du_pc(donnees.path()).unwrap();
        let raison = |chemin: PathBuf| zones.raison(&fs::canonicalize(chemin).unwrap());
        let systeme = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        assert_eq!(raison(systeme.clone()), Some(SYSTEME));
        assert_eq!(raison(systeme.join("System32")), Some(SYSTEME));
        assert_eq!(raison(systeme.parent().unwrap().to_path_buf()), Some(DISQUE));
        let profil = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        assert_eq!(raison(profil.join("AppData")), Some(CONTIENT));
        assert_eq!(raison(profil), Some(PROFIL));
        assert_eq!(raison(donnees.path().to_path_buf()), Some(ARIA));
        assert_eq!(raison(std::env::current_exe().unwrap()), Some(ARIA));
        let libre = tempfile::tempdir().unwrap();
        assert_eq!(raison(libre.path().to_path_buf()), None);
    }
}
