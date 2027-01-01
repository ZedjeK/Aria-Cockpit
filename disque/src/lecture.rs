//! Lire un dossier en une fois : le nom, les deux tailles, la date et le genre de chaque élément, sans ouvrir les
//! fichiers un par un. Lecture seule ; les jonctions et les liens symboliques sont signalés, jamais suivis.
//!
//! Les noms restent en UTF-16, tels que Windows les donne : un nom que l'UTF-8 ne sait pas écrire se rouvre quand même.

/// Ce qu'est un élément d'un dossier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    Dossier,
    Fichier,
    /// Une jonction, un point de montage ou un lien symbolique : son contenu est ailleurs, il n'est pas compté.
    Lien,
}

/// Un élément d'un dossier, le temps de sa lecture.
#[derive(Debug, Clone, Copy)]
pub struct Element<'a> {
    pub nom: &'a [u16],
    pub genre: Genre,
    /// La taille réelle, en octets.
    pub taille: u64,
    /// La place occupée sur le disque, en octets.
    pub place: u64,
    /// La dernière modification, en secondes Unix (0 : inconnue).
    pub modifie: i64,
    /// Son contenu est resté en ligne (OneDrive) : le lire le téléchargerait.
    pub en_ligne: bool,
}

const ATTRIBUT_DOSSIER: u32 = 0x10;
const ATTRIBUT_REPARSE: u32 = 0x400;
/// Hors ligne, rappelé à l'ouverture ou rappelé à la lecture.
const ATTRIBUTS_EN_LIGNE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
const REPARSE_MONTAGE: u32 = 0xA000_0003;
const REPARSE_LIEN: u32 = 0xA000_000C;

/// Où commence le nom dans `FILE_FULL_DIR_INFO`.
const DEBUT_DU_NOM: usize = 68;

fn u32_a(octets: &[u8], position: usize) -> Option<u32> {
    let fin = position.checked_add(4)?;
    Some(u32::from_le_bytes(octets.get(position..fin)?.try_into().ok()?))
}

fn i64_a(octets: &[u8], position: usize) -> Option<i64> {
    let fin = position.checked_add(8)?;
    Some(i64::from_le_bytes(octets.get(position..fin)?.try_into().ok()?))
}

/// Ces attributs disent-ils que le contenu n'est pas sur le PC ?
pub(crate) const fn contenu_en_ligne(attributs: u32) -> bool {
    attributs & ATTRIBUTS_EN_LIGNE != 0
}

/// Un FILETIME (centaines de nanosecondes depuis 1601) en secondes Unix.
fn secondes_unix(filetime: i64) -> i64 {
    const DE_1601_A_1970: i64 = 116_444_736_000_000_000;
    (filetime.max(DE_1601_A_1970) - DE_1601_A_1970) / 10_000_000
}

/// Donne à `recevoir` chaque élément d'un tampon rempli par Windows (suite de `FILE_FULL_DIR_INFO`). Chaque position est
/// vérifiée : un tampon abîmé par un pilote arrête la lecture, il ne fait pas lire à côté.
fn decouper(tampon: &[u8], nom: &mut Vec<u16>, recevoir: &mut dyn FnMut(Element<'_>)) -> Option<()> {
    let mut debut = 0_usize;
    loop {
        let element = tampon.get(debut..)?;
        let suivant = u32_a(element, 0)?;
        let attributs = u32_a(element, 56)?;
        let longueur = usize::try_from(u32_a(element, 60)?).ok()?;
        let fin = DEBUT_DU_NOM.checked_add(longueur)?;
        nom.clear();
        nom.extend(
            element
                .get(DEBUT_DU_NOM..fin)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p)),
        );
        const POINT: u16 = b'.' as u16;
        if !matches!(nom.as_slice(), [] | [POINT] | [POINT, POINT]) {
            // Pour un point de reparse, Windows range sa marque dans ce champ. OneDrive et la déduplication en posent
            // aussi sur de vrais contenus : seuls les montages et les liens mènent ailleurs.
            let ailleurs = attributs & ATTRIBUT_REPARSE != 0
                && matches!(u32_a(element, 64)?, REPARSE_MONTAGE | REPARSE_LIEN);
            recevoir(Element {
                nom,
                genre: if ailleurs {
                    Genre::Lien
                } else if attributs & ATTRIBUT_DOSSIER != 0 {
                    Genre::Dossier
                } else {
                    Genre::Fichier
                },
                taille: u64::try_from(i64_a(element, 40)?).unwrap_or(0),
                place: u64::try_from(i64_a(element, 48)?).unwrap_or(0),
                modifie: secondes_unix(i64_a(element, 24)?),
                en_ligne: contenu_en_ligne(attributs),
            });
        }
        if suivant == 0 {
            return Some(());
        }
        debut = debut.checked_add(usize::try_from(suivant).ok()?)?;
    }
}

/// Le chemin tel que Windows l'ouvre au-delà de 260 caractères, terminé par un zéro.
pub(crate) fn chemin_pour_windows(chemin: &[u16]) -> Vec<u16> {
    const LONG: usize = 240;
    let mut complet = if chemin.len() < LONG {
        chemin.to_vec()
    } else {
        chemin_exact(chemin)
    };
    complet.push(0);
    complet
}

/// Le chemin que Windows prend à la lettre, quelle que soit sa longueur : un nom qui finit par un point ou une espace
/// n'y devient pas celui du fichier d'à côté.
pub(crate) fn chemin_exact(chemin: &[u16]) -> Vec<u16> {
    let deja = "\\\\?\\".encode_utf16().collect::<Vec<_>>();
    let reseau = "\\\\".encode_utf16().collect::<Vec<_>>();
    if chemin.starts_with(&deja) {
        chemin.to_vec()
    } else if let Some(reste) = chemin.strip_prefix(reseau.as_slice()) {
        "\\\\?\\UNC\\"
            .encode_utf16()
            .chain(reste.iter().copied())
            .collect()
    } else {
        [deja.as_slice(), chemin].concat()
    }
}

/// Ce qui sert d'une lecture à l'autre : un tampon de 64 Kio, aligné comme Windows le demande.
pub struct Lecteur {
    #[cfg_attr(not(windows), allow(dead_code))]
    tampon: Vec<u64>,
    #[cfg_attr(not(windows), allow(dead_code))]
    nom: Vec<u16>,
}

impl Default for Lecteur {
    fn default() -> Self {
        Self {
            tampon: vec![0; 8192],
            nom: Vec::with_capacity(260),
        }
    }
}

#[cfg(windows)]
impl Lecteur {
    /// Donne à `recevoir` chaque élément du dossier, dans l'ordre de Windows.
    ///
    /// # Errors
    /// Le dossier ne s'ouvre pas ou ne se lit pas jusqu'au bout ; ce qui a été lu avant a déjà été donné.
    pub fn lire(
        &mut self,
        dossier: &[u16],
        recevoir: &mut dyn FnMut(Element<'_>),
    ) -> windows::core::Result<()> {
        use windows::Win32::Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_INVALID_DATA, ERROR_NO_MORE_FILES, HANDLE,
        };
        use windows::Win32::Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, FileFullDirectoryInfo, FileFullDirectoryRestartInfo,
            GetFileInformationByHandleEx, OPEN_EXISTING,
        };
        use windows::core::{Error, Owned, PCWSTR};

        let chemin = chemin_pour_windows(dossier);
        // SAFETY : `chemin` finit par un zéro et vit pendant l'appel ; la poignée rendue est fermée par `Owned`.
        #[allow(unsafe_code)]
        let poignee: Owned<HANDLE> = unsafe {
            Owned::new(CreateFileW(
                PCWSTR(chemin.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )?)
        };
        let octets = self.tampon.len() * size_of::<u64>();
        let taille = u32::try_from(octets).map_err(|_| Error::from(ERROR_INVALID_DATA))?;
        let mut classe = FileFullDirectoryRestartInfo;
        loop {
            // SAFETY : le tampon appartient à `self`, fait `taille` octets et reste en place pendant l'appel.
            #[allow(unsafe_code)]
            let lu = unsafe {
                GetFileInformationByHandleEx(*poignee, classe, self.tampon.as_mut_ptr().cast(), taille)
            };
            if let Err(erreur) = lu {
                let code = erreur.code();
                // La racine d'un volume vide répond « fichier introuvable » dès la première lecture.
                let vide =
                    classe == FileFullDirectoryRestartInfo && code == ERROR_FILE_NOT_FOUND.to_hresult();
                return if vide || code == ERROR_NO_MORE_FILES.to_hresult() {
                    Ok(())
                } else {
                    Err(erreur)
                };
            }
            classe = FileFullDirectoryInfo;
            // SAFETY : les mêmes octets, tous écrits (à zéro dès la création du tampon), lus sans être changés.
            #[allow(unsafe_code)]
            let lus = unsafe { std::slice::from_raw_parts(self.tampon.as_ptr().cast::<u8>(), octets) };
            decouper(lus, &mut self.nom, recevoir).ok_or_else(|| Error::from(ERROR_INVALID_DATA))?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(texte: &str) -> Vec<u16> {
        texte.encode_utf16().collect()
    }

    /// Un élément comme Windows l'écrit, aligné sur huit octets.
    fn element(nom: &str, attributs: u32, marque: u32, taille: i64, place: i64, dernier: bool) -> Vec<u8> {
        let nom: Vec<u8> = utf16(nom).iter().flat_map(|c| c.to_le_bytes()).collect();
        let mut octets = vec![0_u8; DEBUT_DU_NOM];
        octets[24..32].copy_from_slice(&116_444_736_010_000_000_i64.to_le_bytes());
        octets[40..48].copy_from_slice(&taille.to_le_bytes());
        octets[48..56].copy_from_slice(&place.to_le_bytes());
        octets[56..60].copy_from_slice(&attributs.to_le_bytes());
        octets[60..64].copy_from_slice(&u32::try_from(nom.len()).unwrap().to_le_bytes());
        octets[64..68].copy_from_slice(&marque.to_le_bytes());
        octets.extend(nom);
        octets.resize(octets.len().next_multiple_of(8), 0);
        if !dernier {
            let suivant = u32::try_from(octets.len()).unwrap();
            octets[0..4].copy_from_slice(&suivant.to_le_bytes());
        }
        octets
    }

    /// Nom, genre, taille, place et date.
    type Lu = (String, Genre, u64, u64, i64);

    fn lire(tampon: &[u8]) -> (Vec<Lu>, bool) {
        let mut lus = Vec::new();
        let entier = decouper(tampon, &mut Vec::new(), &mut |e| {
            lus.push((
                String::from_utf16_lossy(e.nom),
                e.genre,
                e.taille,
                e.place,
                e.modifie,
            ));
        });
        (lus, entier.is_some())
    }

    #[test]
    fn chaque_element_garde_son_genre_ses_tailles_et_sa_date() {
        let mut tampon = element(".", ATTRIBUT_DOSSIER, 0, 0, 0, false);
        tampon.extend(element("..", ATTRIBUT_DOSSIER, 0, 0, 0, false));
        tampon.extend(element("été", ATTRIBUT_DOSSIER, 0, 0, 0, false));
        tampon.extend(element(
            "lien",
            ATTRIBUT_DOSSIER | ATTRIBUT_REPARSE,
            REPARSE_MONTAGE,
            0,
            0,
            false,
        ));
        // OneDrive : un point de reparse qui n'est pas un lien reste un vrai fichier.
        tampon.extend(element(
            "nuage.txt",
            ATTRIBUT_REPARSE,
            0x9000_001A,
            5000,
            0,
            false,
        ));
        tampon.extend(element("a.bin", 0x20, 0, 100, 4096, true));
        let (lus, entier) = lire(&tampon);
        assert!(entier);
        assert_eq!(
            lus,
            [
                ("été".to_owned(), Genre::Dossier, 0, 0, 1),
                ("lien".to_owned(), Genre::Lien, 0, 0, 1),
                ("nuage.txt".to_owned(), Genre::Fichier, 5000, 0, 1),
                ("a.bin".to_owned(), Genre::Fichier, 100, 4096, 1),
            ]
        );
    }

    #[test]
    fn un_contenu_reste_en_ligne_se_voit_sans_ouvrir_le_fichier() {
        for (attributs, attendu) in [(0x20, false), (0x1000, true), (0x4_0000, true), (0x40_0420, true)] {
            let mut vu = None;
            let tampon = element("a", attributs, 0x9000_001A, 10, 0, true);
            decouper(&tampon, &mut Vec::new(), &mut |e| vu = Some(e.en_ligne)).unwrap();
            assert_eq!(vu, Some(attendu), "{attributs:#x}");
        }
    }

    #[test]
    fn un_tampon_abime_s_arrete_sans_paniquer() {
        let sain = element("a.bin", 0, 0, 1, 1, true);
        // Coupé n'importe où.
        for fin in 0..DEBUT_DU_NOM + 10 {
            assert!(!lire(&sain[..fin]).1, "coupé à {fin}");
        }
        // Un nom plus long que le tampon, puis un suivant hors du tampon.
        let mut nom_trop_long = sain.clone();
        nom_trop_long[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(lire(&nom_trop_long), (Vec::new(), false));
        let mut suivant_dehors = sain;
        suivant_dehors[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!lire(&suivant_dehors).1);
    }

    #[test]
    fn une_date_absente_vaut_zero() {
        assert_eq!(secondes_unix(0), 0);
        assert_eq!(secondes_unix(i64::MIN), 0);
        assert_eq!(secondes_unix(116_444_736_000_000_000 + 25_000_000), 2);
    }

    #[test]
    fn seul_un_chemin_long_prend_le_prefixe() {
        let long = format!(r"C:\{}", "a".repeat(250));
        let reseau = format!(r"\\serveur\{}", "a".repeat(250));
        let deja = format!(r"\\?\C:\{}", "a".repeat(250));
        for (donne, attendu) in [
            (r"C:\court".to_owned(), r"C:\court".to_owned()),
            (long.clone(), format!(r"\\?\{long}")),
            (reseau.clone(), format!(r"\\?\UNC\{}", &reseau[2..])),
            (deja.clone(), deja),
        ] {
            let rendu = chemin_pour_windows(&utf16(&donne));
            assert_eq!(rendu.last(), Some(&0));
            assert_eq!(String::from_utf16_lossy(&rendu[..rendu.len() - 1]), attendu);
        }
    }
}
