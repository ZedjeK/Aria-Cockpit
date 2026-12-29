//! Ce que l'analyse relève des fichiers en passant, sans les garder un par un : les plus gros, et ce que pèsent chaque
//! extension et chaque tranche d'âge. Chaque ouvrier tient le sien ; ils se réunissent à la fin, sans verrou.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use serde::Serialize;

use crate::arbre::{Id, Mesure};
use crate::lecture::Element;

/// Combien de plus gros fichiers sont retenus.
pub const GROS: usize = 1000;

/// Combien d'extensions une famille montre.
const EXTENSIONS_PAR_FAMILLE: usize = 30;

/// Un des plus gros fichiers. L'ordre des champs fait le classement : la taille réelle d'abord.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Gros {
    pub taille: u64,
    pub place: u64,
    pub modifie: i64,
    /// Le dossier qui le contient.
    pub dossier: Id,
    pub nom: Box<[u16]>,
}

/// Des fichiers additionnés.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cumul {
    pub taille: u64,
    pub place: u64,
    pub fichiers: u64,
}

impl Cumul {
    fn cumuler(&mut self, autre: Self) {
        self.taille = self.taille.saturating_add(autre.taille);
        self.place = self.place.saturating_add(autre.place);
        self.fichiers = self.fichiers.saturating_add(autre.fichiers);
    }

    fn retirer(&mut self, parti: Self) {
        self.taille = self.taille.saturating_sub(parti.taille);
        self.place = self.place.saturating_sub(parti.place);
        self.fichiers = self.fichiers.saturating_sub(parti.fichiers);
    }

    fn poids(&self, mesure: Mesure) -> u64 {
        match mesure {
            Mesure::Taille => self.taille,
            Mesure::Place => self.place,
        }
    }
}

/// Une extension, une famille d'extensions ou une tranche d'âge, et ce qu'elle pèse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// Une extension s'écrit sans son point ; vide pour les fichiers qui n'en ont pas.
    pub nom: String,
    #[serde(flatten)]
    pub cumul: Cumul,
}

/// Des extensions du même usage, les plus lourdes d'abord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Famille {
    #[serde(flatten)]
    pub part: Part,
    pub extensions: Vec<Part>,
}

/// Les tranches d'âge, d'après la dernière modification : leur nom et leur limite en jours, exclue.
const TRANCHES: [(&str, i64); 6] = [
    ("Moins d'un mois", 30),
    ("1 à 6 mois", 182),
    ("6 mois à 1 an", 365),
    ("1 à 2 ans", 730),
    ("2 à 5 ans", 1826),
    ("Plus de 5 ans", i64::MAX),
];

const SECONDES_PAR_JOUR: i64 = 86_400;

/// Une date dans le futur, d'une horloge décalée, compte comme récente ; pas de date, comme inconnue.
fn tranche(modifie: i64, maintenant: i64) -> usize {
    if modifie <= 0 {
        return TRANCHES.len();
    }
    let jours = maintenant.saturating_sub(modifie) / SECONDES_PAR_JOUR;
    TRANCHES
        .iter()
        .position(|(_, limite)| jours < *limite)
        .unwrap_or(TRANCHES.len() - 1)
}

/// Écrit dans `ext` l'extension en minuscules, sans son point ; vide pour un fichier qui n'en a pas, « .gitignore »
/// compris. Une extension faite de chiffres (« sauvegarde.zip.001 ») cède la place à la précédente.
pub(crate) fn extension(mut nom: &[u16], ext: &mut String) {
    const POINT: u16 = b'.' as u16;
    const LONGUEUR_MAX: usize = 12;
    ext.clear();
    for _ in 0..3 {
        let Some(point) = nom.iter().rposition(|c| *c == POINT) else {
            return;
        };
        let suite = nom.get(point + 1..).unwrap_or_default();
        if point == 0 || suite.is_empty() || suite.len() > LONGUEUR_MAX || suite.contains(&u16::from(b' ')) {
            return;
        }
        if !suite
            .iter()
            .all(|c| (u16::from(b'0')..=u16::from(b'9')).contains(c))
        {
            ext.extend(
                char::decode_utf16(suite.iter().copied())
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .flat_map(char::to_lowercase),
            );
            return;
        }
        nom = nom.get(..point).unwrap_or_default();
    }
}

/// Le relevé d'une analyse.
#[derive(Debug)]
pub struct Releve {
    maintenant: i64,
    /// Le plus petit des retenus en tête, pour l'écarter vite.
    gros: BinaryHeap<Reverse<Gros>>,
    extensions: HashMap<Box<str>, Cumul>,
    ages: [Cumul; TRANCHES.len() + 1],
    /// L'extension du fichier en cours, réécrite à chaque fois.
    ext: String,
}

impl Releve {
    /// Un relevé vide. `maintenant`, en secondes Unix, sert à compter l'âge.
    #[must_use]
    pub fn nouveau(maintenant: i64) -> Self {
        Self {
            maintenant,
            gros: BinaryHeap::new(),
            extensions: HashMap::new(),
            ages: Default::default(),
            ext: String::new(),
        }
    }

    /// Compte un fichier.
    pub fn compter(&mut self, dossier: Id, e: &Element<'_>) {
        let cumul = Cumul {
            taille: e.taille,
            place: e.place,
            fichiers: 1,
        };
        extension(e.nom, &mut self.ext);
        if let Some(c) = self.extensions.get_mut(self.ext.as_str()) {
            c.cumuler(cumul);
        } else {
            self.extensions.insert(self.ext.as_str().into(), cumul);
        }
        if let Some(c) = self.ages.get_mut(tranche(e.modifie, self.maintenant)) {
            c.cumuler(cumul);
        }
        // La plupart des fichiers sont trop petits : leur nom n'est même pas copié.
        if e.taille > 0 && (self.gros.len() < GROS || self.gros.peek().is_some_and(|g| e.taille > g.0.taille))
        {
            self.retenir(Gros {
                taille: e.taille,
                place: e.place,
                modifie: e.modifie,
                dossier,
                nom: e.nom.into(),
            });
        }
    }

    fn retenir(&mut self, gros: Gros) {
        self.gros.push(Reverse(gros));
        if self.gros.len() > GROS {
            self.gros.pop();
        }
    }

    /// Ajoute ce qu'un autre ouvrier a relevé.
    pub fn reunir(&mut self, autre: Self) {
        for (ext, cumul) in autre.extensions {
            self.extensions.entry(ext).or_default().cumuler(cumul);
        }
        for (ici, la) in self.ages.iter_mut().zip(autre.ages) {
            ici.cumuler(la);
        }
        for g in autre.gros {
            self.retenir(g.0);
        }
    }

    /// Retire ce qui est parti du disque : `parti` en est le relevé, fait à la même date que celui-ci, et `est_parti`
    /// dit si un des plus gros fichiers en faisait partie. Les plus gros qui restent sont toujours les plus gros ; la
    /// liste est seulement plus courte.
    pub fn retirer(&mut self, parti: &Self, est_parti: impl Fn(&Gros) -> bool) {
        for (ext, cumul) in &parti.extensions {
            if let Some(ici) = self.extensions.get_mut(ext) {
                ici.retirer(*cumul);
            }
        }
        self.extensions.retain(|_, cumul| cumul.fichiers > 0);
        for (ici, la) in self.ages.iter_mut().zip(parti.ages) {
            ici.retirer(la);
        }
        self.gros.retain(|g| !est_parti(&g.0));
    }

    /// La date dont ce relevé compte l'âge des fichiers.
    #[must_use]
    pub fn date(&self) -> i64 {
        self.maintenant
    }

    /// Les plus gros fichiers, dans un ordre quelconque.
    pub fn gros(&self) -> impl Iterator<Item = &Gros> {
        self.gros.iter().map(|g| &g.0)
    }

    /// Ce que pèse chaque tranche d'âge, de la plus récente à la plus ancienne ; les fichiers sans date à la fin, s'il y
    /// en a.
    #[must_use]
    pub fn ages(&self) -> Vec<Part> {
        let noms = TRANCHES.iter().map(|(nom, _)| *nom).chain(["Date inconnue"]);
        noms.zip(self.ages)
            .enumerate()
            .filter(|(rang, (_, cumul))| *rang < TRANCHES.len() || cumul.fichiers > 0)
            .map(|(_, (nom, cumul))| Part {
                nom: nom.to_owned(),
                cumul,
            })
            .collect()
    }

    /// Ce que pèse chaque famille de fichiers, la plus lourde d'abord.
    #[must_use]
    pub fn familles(&self, mesure: Mesure) -> Vec<Famille> {
        let mut par_nom: HashMap<&str, Famille> = HashMap::new();
        for (ext, cumul) in &self.extensions {
            let nom = famille(ext);
            let f = par_nom.entry(nom).or_insert_with(|| Famille {
                part: Part {
                    nom: nom.to_owned(),
                    cumul: Cumul::default(),
                },
                extensions: Vec::new(),
            });
            f.part.cumul.cumuler(*cumul);
            f.extensions.push(Part {
                nom: ext.to_string(),
                cumul: *cumul,
            });
        }
        let ordre = |a: &Part, b: &Part| {
            (b.cumul.poids(mesure).cmp(&a.cumul.poids(mesure))).then_with(|| a.nom.cmp(&b.nom))
        };
        let mut familles: Vec<Famille> = par_nom.into_values().collect();
        for f in &mut familles {
            f.extensions.sort_by(ordre);
            f.extensions.truncate(EXTENSIONS_PAR_FAMILLE);
        }
        familles.sort_by(|a, b| ordre(&a.part, &b.part));
        familles
    }
}

/// Le nom d'une famille, s'il en est un.
pub(crate) fn famille_connue(nom: &str) -> Option<&'static str> {
    let noms = FAMILLES.iter().map(|(nom, _)| *nom);
    noms.chain([SANS_EXTENSION, AUTRES]).find(|n| *n == nom)
}

const SANS_EXTENSION: &str = "Sans extension";
const AUTRES: &str = "Autres";

pub(crate) fn famille(ext: &str) -> &'static str {
    if ext.is_empty() {
        return SANS_EXTENSION;
    }
    FAMILLES
        .iter()
        .find(|(_, exts)| exts.split(' ').any(|e| e == ext))
        .map_or(AUTRES, |(nom, _)| nom)
}

/// Les familles d'Aria-Scope, et leurs extensions.
const FAMILLES: [(&str, &str); 13] = [
    (
        "Vidéos",
        "mp4 mkv avi mov wmv flv webm m4v mpg mpeg ts m2ts vob 3gp",
    ),
    (
        "Images",
        "jpg jpeg png gif bmp tif tiff webp heic heif avif raw cr2 cr3 nef arw dng psd svg ico",
    ),
    ("Audio", "mp3 flac wav aac ogg opus m4a wma aiff alac mid midi"),
    (
        "Archives",
        "zip rar 7z tar gz tgz bz2 xz zst cab lz4 lzma whl nupkg",
    ),
    ("Images disque et VM", "iso img vhd vhdx vmdk vdi qcow2 wim esd"),
    (
        "Documents",
        "pdf doc docx xls xlsx ppt pptx odt ods odp rtf txt md epub csv tex sty bib",
    ),
    (
        "Code",
        "go js mjs jsx tsx py pyc c h cpp hpp cs java class rs rb php html css scss json xml yaml yml toml sh ps1 bat \
         lua sql svelte vue kt swift",
    ),
    (
        "Programmes et bibliothèques",
        "exe dll sys msi msp msu so dylib bin jar jmod apk appx msix ocx efi a lib pdb mui cat manifest mum node pyd",
    ),
    (
        "Jeux",
        "pak vpk upk uasset umap ubulk bsa ba2 esm esp forge bnk wem big pck ucas utoc",
    ),
    (
        "3D et impression 3D",
        "stl obj 3mf ctb goo cbddlp photon pwmx lys chitubox fbx blend gcode step stp",
    ),
    (
        "Bases de données",
        "db sqlite sqlite3 mdb accdb ldf mdf ndf ost pst edb",
    ),
    ("Polices", "ttf ttc otf woff woff2 fon pfb pfm afm"),
    (
        "Temporaires et journaux",
        "tmp temp log dmp etl evtx bak old cache crdownload part pf",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lecture::Genre;

    const JOUR: i64 = SECONDES_PAR_JOUR;
    const MAINTENANT: i64 = 2_000_000_000;

    fn compter(r: &mut Releve, nom: &str, taille: u64, modifie: i64) {
        let nom: Vec<u16> = nom.encode_utf16().collect();
        r.compter(
            7,
            &Element {
                nom: &nom,
                genre: Genre::Fichier,
                taille,
                place: taille * 2,
                modifie,
                en_ligne: false,
            },
        );
    }

    #[test]
    fn l_extension_se_lit_comme_dans_scope() {
        let lue = |nom: &str| {
            let mut ext = "ancienne".to_owned();
            extension(&nom.encode_utf16().collect::<Vec<_>>(), &mut ext);
            ext
        };
        assert_eq!(lue("Film.MKV"), "mkv");
        assert_eq!(lue("sauvegarde.zip.001"), "zip");
        assert_eq!(lue("libfoo.so.1.2"), "so");
        assert_eq!(lue("ÉTÉ.ÉTÉ"), "été");
        for sans in [
            "LISEZMOI",
            ".gitignore",
            "fin.",
            "1.2.3.4.5",
            "M. Dupont et fils",
            "a.extensiontroplongue",
            "",
        ] {
            assert_eq!(lue(sans), "", "{sans}");
        }
    }

    #[test]
    fn chaque_fichier_a_sa_tranche_d_age() {
        for (jours, attendue) in [
            (0, 0),
            (29, 0),
            (30, 1),
            (181, 1),
            (182, 2),
            (365, 3),
            (730, 4),
            (1826, 5),
        ] {
            assert_eq!(
                tranche(MAINTENANT - jours * JOUR, MAINTENANT),
                attendue,
                "{jours} jours"
            );
        }
        assert_eq!(tranche(MAINTENANT + 9 * JOUR, MAINTENANT), 0, "horloge décalée");
        assert_eq!(tranche(0, MAINTENANT), TRANCHES.len(), "sans date");
        assert_eq!(tranche(1, i64::MAX), 5, "aucun débordement");
    }

    #[test]
    fn les_familles_reunissent_leurs_extensions_la_plus_lourde_d_abord() {
        let mut r = Releve::nouveau(MAINTENANT);
        compter(&mut r, "a.mkv", 50, MAINTENANT);
        compter(&mut r, "b.MP4", 60, MAINTENANT);
        compter(&mut r, "c.xyz", 200, 0);
        compter(&mut r, "sans", 1, 0);
        let familles = r.familles(Mesure::Taille);
        let noms: Vec<&str> = familles.iter().map(|f| f.part.nom.as_str()).collect();
        assert_eq!(noms, ["Autres", "Vidéos", "Sans extension"]);
        assert_eq!(familles[1].part.cumul.taille, 110);
        assert_eq!(familles[1].part.cumul.place, 220);
        let extensions: Vec<&str> = familles[1].extensions.iter().map(|e| e.nom.as_str()).collect();
        assert_eq!(extensions, ["mp4", "mkv"]);
        let ages = r.ages();
        assert_eq!((ages.len(), ages[0].cumul.fichiers), (7, 2));
        assert_eq!(
            (ages[6].nom.as_str(), ages[6].cumul.taille),
            ("Date inconnue", 201)
        );
    }

    #[test]
    fn ce_qui_est_parti_ne_compte_plus() {
        let mut tout = Releve::nouveau(MAINTENANT);
        let mut parti = Releve::nouveau(tout.date());
        for (nom, taille) in [("a.mkv", 50), ("b.mkv", 60), ("c.iso", 200)] {
            compter(&mut tout, nom, taille, MAINTENANT);
        }
        compter(&mut parti, "c.iso", 200, MAINTENANT);
        // Grossi depuis l'analyse : rien ne passe sous zéro.
        compter(&mut parti, "b.mkv", 70, MAINTENANT);
        tout.retirer(&parti, |g| g.taille >= 60);
        let familles = tout.familles(Mesure::Taille);
        assert_eq!(familles.len(), 1, "une extension sans fichier ne se montre plus");
        assert_eq!(familles[0].part.cumul.taille, 40);
        assert_eq!(tout.ages()[0].cumul.fichiers, 1);
        assert_eq!(tout.gros().map(|g| g.taille).collect::<Vec<_>>(), [50]);
    }

    #[test]
    fn une_extension_n_a_qu_une_famille() {
        let mut vues = std::collections::HashSet::new();
        for (nom, exts) in FAMILLES {
            for e in exts.split(' ') {
                assert!(!e.is_empty() && vues.insert(e), "{e} revient dans {nom}");
            }
        }
    }

    #[test]
    fn seuls_les_plus_gros_restent_meme_releves_par_plusieurs_ouvriers() {
        let mut a = Releve::nouveau(MAINTENANT);
        let mut b = Releve::nouveau(MAINTENANT);
        for i in 0..1500_u64 {
            compter(
                if i % 2 == 0 { &mut a } else { &mut b },
                &format!("{i}.bin"),
                i,
                1,
            );
        }
        a.reunir(b);
        let mut tailles: Vec<u64> = a.gros().map(|g| g.taille).collect();
        tailles.sort_unstable();
        assert_eq!(tailles, (500..1500).collect::<Vec<u64>>());
        assert_eq!(a.familles(Mesure::Taille)[0].part.cumul.fichiers, 1500);
    }
}
