//! Le nettoyage : analyse de l'espace récupérable (lecture seule), puis suppression des seuls éléments choisis. Rien
//! n'est supprimé hors des dossiers que `Chemins` nomme, et les outils de Windows (DISM, Nettoyage de disque, la
//! commande de l'optimisation de la distribution) passent par [`Outils`], remplacé par un faux dans les tests.

pub mod securise;

/// Pour les essais sur le vrai PC : la même vérification que la suppression.
#[cfg(test)]
pub(crate) use self::securise::racine_sure as racine_sure_pour_les_essais;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use self::securise::{Bilan, mesurer, supprimer};

/// Âge minimal des fichiers temporaires supprimés.
pub const AGE_DES_TEMPORAIRES: Duration = Duration::from_secs(7 * 86_400);
/// Âge à partir duquel un fichier de cache de shaders compte comme ancien.
pub const AGE_DES_SHADERS: Duration = Duration::from_secs(30 * 86_400);

/// Ce que le nettoyage sait vider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Genre {
    FichiersTemporaires,
    Distribution,
    Composants,
    CachesAnciens,
    Caches,
    Plantages,
    Miniatures,
    AncienWindows,
}

/// Les seuls emplacements où le nettoyage a le droit d'agir. Rien d'autre n'est jamais supprimé.
#[derive(Debug, Clone, Default)]
pub struct Chemins {
    pub temporaires: Vec<PathBuf>,
    pub caches_de_shaders: Vec<PathBuf>,
    pub dossiers_de_plantage: Vec<PathBuf>,
    pub fichiers_de_plantage: Vec<PathBuf>,
    pub distribution: PathBuf,
    pub ancien_windows: PathBuf,
    pub lecteur_systeme: PathBuf,
    /// Où l'Explorateur garde ses miniatures (`thumbcache_*.db`) : mesuré, jamais vidé à la main.
    pub miniatures: PathBuf,
    /// Les dossiers vitaux, jamais une racine de nettoyage.
    pub vitaux: Vec<PathBuf>,
}

impl Genre {
    /// Le compte de la personne en a une part, qui se nettoie sans les droits.
    #[must_use]
    pub fn du_compte(self) -> bool {
        matches!(
            self,
            Self::FichiersTemporaires | Self::CachesAnciens | Self::Caches | Self::Plantages
        )
    }

    /// Windows en a une part, qui demande les droits.
    #[must_use]
    pub fn du_systeme(self) -> bool {
        !matches!(self, Self::CachesAnciens | Self::Caches)
    }
}

impl Chemins {
    /// La part du compte, et celle de Windows (sous `windows`). La première se nettoie sans droits, la seconde avec :
    /// ce qui a les droits n'efface que sous le dossier de Windows, jamais dans un profil qu'un programme quelconque
    /// peut remplir de jonctions, ni dans un dossier temporaire déplacé ailleurs.
    #[must_use]
    pub fn separes(&self, windows: &Path) -> (Self, Self) {
        // Windows ne distingue pas les majuscules, et ne les écrit pas toujours pareil.
        let bas = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        let racine = bas(windows);
        let part = |chemins: &[PathBuf], de_windows: bool| -> Vec<PathBuf> {
            chemins
                .iter()
                .filter(|c| bas(c).starts_with(&racine) == de_windows)
                .cloned()
                .collect()
        };
        let compte = Self {
            temporaires: part(&self.temporaires, false),
            caches_de_shaders: part(&self.caches_de_shaders, false),
            dossiers_de_plantage: part(&self.dossiers_de_plantage, false),
            fichiers_de_plantage: part(&self.fichiers_de_plantage, false),
            lecteur_systeme: self.lecteur_systeme.clone(),
            vitaux: self.vitaux.clone(),
            ..Self::default()
        };
        let systeme = Self {
            temporaires: part(&self.temporaires, true),
            caches_de_shaders: Vec::new(),
            dossiers_de_plantage: part(&self.dossiers_de_plantage, true),
            fichiers_de_plantage: part(&self.fichiers_de_plantage, true),
            ..self.clone()
        };
        (compte, systeme)
    }
}

/// L'élément que le Nettoyage de disque de Windows vide, à notre place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementDeDisque {
    AncienWindows,
    Miniatures,
}

/// Ce que Windows fait lui-même.
pub trait Outils {
    /// La commande officielle `Delete-DeliveryOptimizationCache`.
    ///
    /// # Errors
    /// La commande est refusée.
    fn vider_la_distribution(&self) -> Result<(), String>;
    /// `DISM /Online /Cleanup-Image /StartComponentCleanup`, sans `/ResetBase` : les mises à jour installées restent
    /// désinstallables. `progression` reçoit le pourcentage.
    ///
    /// # Errors
    /// DISM échoue.
    fn nettoyer_les_composants(&self, progression: &mut dyn FnMut(f64)) -> Result<(), String>;
    /// Le Nettoyage de disque, avec un profil réservé qui ne coche que cet élément.
    ///
    /// # Errors
    /// L'outil est absent ou refuse.
    fn nettoyage_de_disque(&self, element: ElementDeDisque) -> Result<(), String>;
    /// L'espace libre du disque système, en octets.
    fn espace_libre(&self, lecteur: &std::path::Path) -> u64;
}

/// Un élément de la liste, avec ce que l'analyse a trouvé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub genre: Genre,
    pub titre: &'static str,
    pub description: &'static str,
    pub par_defaut: bool,
    /// Taille récupérable estimée ; `None` si elle ne se connaît qu'après.
    pub octets: Option<u64>,
    pub fichiers: u32,
    /// La conséquence à connaître.
    pub avertissement: Option<&'static str>,
    /// Peut prendre plusieurs minutes.
    pub long: bool,
}

impl Element {
    /// Rien à nettoyer : la taille est connue et nulle.
    #[must_use]
    pub fn est_vide(&self) -> bool {
        self.octets == Some(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Statut {
    Fait,
    EnPartie,
    Echec,
}

/// Ce qu'un élément a donné.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resultat {
    pub genre: Genre,
    pub titre: &'static str,
    pub statut: Statut,
    pub liberes: u64,
    pub fichiers: u32,
    pub ignores: u32,
    pub erreur: Option<String>,
}

fn somme(bilans: impl Iterator<Item = Bilan>) -> Bilan {
    bilans.fold(Bilan::default(), Bilan::plus)
}

fn il_y_a(maintenant: SystemTime, duree: Duration) -> SystemTime {
    maintenant.checked_sub(duree).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Les fichiers `thumbcache_*.db` posés directement dans le dossier de l'Explorateur : les autres fichiers du dossier
/// (cache d'icônes, journaux) ne sont pas comptés.
fn mesurer_les_miniatures(dossier: &std::path::Path) -> Bilan {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Bilan::default();
    };
    somme(entrees.filter_map(Result::ok).filter_map(|e| {
        let nom = e.file_name().to_string_lossy().to_lowercase();
        let metadonnees = e.metadata().ok()?;
        (nom.starts_with("thumbcache_") && nom.ends_with(".db") && metadonnees.is_file()).then_some(Bilan {
            octets: metadonnees.len(),
            fichiers: 1,
            ignores: 0,
        })
    }))
}

fn mesurer_des_fichiers(fichiers: &[PathBuf]) -> Bilan {
    somme(fichiers.iter().filter_map(|f| {
        let m = std::fs::symlink_metadata(f).ok()?;
        m.is_file().then_some(Bilan {
            octets: m.len(),
            fichiers: 1,
            ignores: 0,
        })
    }))
}

/// L'analyse : la liste des éléments, avec leur taille. Lecture seule.
#[must_use]
pub fn analyser(chemins: &Chemins, maintenant: SystemTime) -> Vec<Element> {
    let temporaires = somme(
        chemins
            .temporaires
            .iter()
            .map(|p| mesurer(p, Some(il_y_a(maintenant, AGE_DES_TEMPORAIRES)))),
    );
    let shaders = somme(chemins.caches_de_shaders.iter().map(|p| mesurer(p, None)));
    let anciens = somme(
        chemins
            .caches_de_shaders
            .iter()
            .map(|p| mesurer(p, Some(il_y_a(maintenant, AGE_DES_SHADERS)))),
    );
    let plantages = somme(chemins.dossiers_de_plantage.iter().map(|p| mesurer(p, None)))
        .plus(mesurer_des_fichiers(&chemins.fichiers_de_plantage));
    let distribution = mesurer(&chemins.distribution, None);
    let miniatures = mesurer_les_miniatures(&chemins.miniatures);
    let mut elements = vec![
        Element {
            genre: Genre::FichiersTemporaires,
            titre: "Fichiers temporaires",
            description: "Fichiers temporaires de Windows et des applications, non modifiés depuis plus de 7 jours. \
                          Ceux en cours d'utilisation sont ignorés.",
            par_defaut: true,
            octets: Some(temporaires.octets),
            fichiers: temporaires.fichiers,
            avertissement: None,
            long: false,
        },
        Element {
            genre: Genre::Distribution,
            titre: "Cache d'Optimisation de la distribution",
            description: "Copies de mises à jour Windows gardées pour les partager. Vidé par la commande officielle de \
                          Windows.",
            par_defaut: true,
            octets: Some(distribution.octets),
            fichiers: distribution.fichiers,
            avertissement: None,
            long: false,
        },
        Element {
            genre: Genre::Composants,
            titre: "Anciens composants des mises à jour Windows",
            description: "Nettoyage officiel de Windows (DISM /StartComponentCleanup, sans /ResetBase) : les mises à \
                          jour installées restent désinstallables.",
            par_defaut: true,
            octets: None,
            fichiers: 0,
            avertissement: None,
            long: true,
        },
        Element {
            genre: Genre::CachesAnciens,
            titre: "Caches de shaders anciens (plus de 30 jours)",
            description: "Fichiers de cache ni créés ni modifiés depuis 30 jours : le plus souvent ceux de jeux que tu \
                          ne lances plus, ou d'anciens pilotes. Les caches récents sont gardés.",
            par_defaut: false,
            octets: Some(anciens.octets),
            fichiers: anciens.fichiers,
            avertissement: Some(
                "Windows ne dit pas quand un cache a servi pour la dernière fois : un jeu lancé souvent mais dont le \
                 cache n'a pas changé depuis un mois recompilera ses shaders, avec quelques saccades à ses premières \
                 parties.",
            ),
            long: false,
        },
        Element {
            genre: Genre::Caches,
            titre: "Caches de shaders (NVIDIA, DirectX…)",
            description: "Tous les caches, récents compris. À vider seulement en cas de saccades ou de bugs graphiques \
                          après une mise à jour du pilote.",
            par_defaut: false,
            octets: Some(shaders.octets),
            fichiers: shaders.fichiers,
            avertissement: Some(
                "Les caches se reconstruisent : les premières parties de chaque jeu seront un peu saccadées.",
            ),
            long: false,
        },
        Element {
            genre: Genre::Plantages,
            titre: "Rapports de plantage (minidumps)",
            description: "Fichiers créés lors d'un écran bleu, du plantage d'une application ou d'un blocage du pilote \
                          graphique.",
            par_defaut: false,
            octets: Some(plantages.octets),
            fichiers: plantages.fichiers,
            avertissement: Some("Utiles pour diagnostiquer un écran bleu : à garder si le PC plante."),
            long: false,
        },
        Element {
            genre: Genre::Miniatures,
            titre: "Miniatures de l'Explorateur",
            description: "Aperçus d'images, de vidéos et de documents que l'Explorateur garde en cache. Vidées par \
                          l'outil officiel Nettoyage de disque.",
            par_defaut: false,
            octets: Some(miniatures.octets),
            fichiers: miniatures.fichiers,
            avertissement: Some(
                "Les miniatures se reconstruisent à l'ouverture de chaque dossier : les dossiers d'images et de \
                 vidéos s'afficheront plus lentement la première fois.",
            ),
            long: false,
        },
    ];
    if chemins.ancien_windows.is_dir() {
        let ancien = mesurer(&chemins.ancien_windows, None);
        elements.push(Element {
            genre: Genre::AncienWindows,
            titre: "Ancienne installation de Windows (Windows.old)",
            description: "Copie de la version précédente de Windows, gardée après une grosse mise à jour (Windows la \
                          supprime d'elle-même après quelques jours). Supprimée par l'outil officiel Nettoyage de disque.",
            par_defaut: false,
            octets: Some(ancien.octets),
            fichiers: ancien.fichiers,
            avertissement: Some("Tu ne pourras plus revenir à la version précédente de Windows."),
            long: true,
        });
    }
    elements
}

/// La place récupérable connue d'une sélection. Les caches anciens font partie de « tous les caches » : choisis
/// ensemble, ils ne sont comptés qu'une fois.
#[must_use]
pub fn a_recuperer(choisis: &[Element]) -> u64 {
    let tous = choisis.iter().any(|e| e.genre == Genre::Caches);
    choisis
        .iter()
        .filter(|e| !(tous && e.genre == Genre::CachesAnciens))
        .filter_map(|e| e.octets)
        .sum()
}

fn depuis_un_bilan(element: &Element, bilan: Bilan) -> Resultat {
    let (statut, erreur) = if bilan.ignores > 0 && bilan.fichiers == 0 {
        (
            Statut::Echec,
            Some("Fichiers en cours d'utilisation ou protégés".to_owned()),
        )
    } else if bilan.ignores > 0 {
        (Statut::EnPartie, None)
    } else {
        (Statut::Fait, None)
    };
    Resultat {
        genre: element.genre,
        titre: element.titre,
        statut,
        liberes: bilan.octets,
        fichiers: bilan.fichiers,
        ignores: bilan.ignores,
        erreur,
    }
}

fn par_un_outil(element: &Element, liberes: u64, issue: Result<(), String>) -> Resultat {
    Resultat {
        genre: element.genre,
        titre: element.titre,
        statut: if issue.is_ok() {
            Statut::Fait
        } else {
            Statut::Echec
        },
        liberes,
        fichiers: 0,
        ignores: 0,
        erreur: issue.err(),
    }
}

/// Nettoie les éléments choisis, dans l'ordre de la liste. `progression` reçoit (faits, total, texte) ; `annule`
/// arrête avant l'élément suivant. Un élément qui échoue n'empêche pas les autres.
pub fn nettoyer(
    chemins: &Chemins,
    outils: &dyn Outils,
    choisis: &[Element],
    maintenant: SystemTime,
    progression: &mut dyn FnMut(usize, usize, &str),
    annule: &dyn Fn() -> bool,
) -> Vec<Resultat> {
    let mut resultats = Vec::new();
    for (rang, element) in choisis.iter().enumerate() {
        if annule() {
            break;
        }
        progression(rang, choisis.len(), &format!("{}…", element.titre));
        resultats.push(match element.genre {
            Genre::FichiersTemporaires => depuis_un_bilan(
                element,
                somme(chemins.temporaires.iter().map(|p| {
                    supprimer(p, Some(il_y_a(maintenant, AGE_DES_TEMPORAIRES)), &chemins.vitaux)
                })),
            ),
            Genre::CachesAnciens => depuis_un_bilan(
                element,
                somme(chemins.caches_de_shaders.iter().map(|p| {
                    supprimer(p, Some(il_y_a(maintenant, AGE_DES_SHADERS)), &chemins.vitaux)
                })),
            ),
            Genre::Caches => depuis_un_bilan(
                element,
                somme(chemins.caches_de_shaders.iter().map(|p| supprimer(p, None, &chemins.vitaux))),
            ),
            Genre::Plantages => depuis_un_bilan(
                element,
                somme(chemins.dossiers_de_plantage.iter().map(|p| supprimer(p, None, &chemins.vitaux)))
                    .plus(supprimer_des_fichiers(&chemins.fichiers_de_plantage)),
            ),
            Genre::Distribution => {
                let avant = mesurer(&chemins.distribution, None).octets;
                let issue = outils.vider_la_distribution();
                let liberes = avant.saturating_sub(mesurer(&chemins.distribution, None).octets);
                par_un_outil(element, liberes, issue)
            }
            Genre::Composants => {
                let avant = outils.espace_libre(&chemins.lecteur_systeme);
                let issue = outils.nettoyer_les_composants(&mut |pourcent| {
                    progression(rang, choisis.len(), &format!("{}… {pourcent:.0} %", element.titre));
                });
                let liberes = outils.espace_libre(&chemins.lecteur_systeme).saturating_sub(avant);
                par_un_outil(element, liberes, issue)
            }
            Genre::AncienWindows => {
                let avant = outils.espace_libre(&chemins.lecteur_systeme);
                match outils.nettoyage_de_disque(ElementDeDisque::AncienWindows) {
                    Err(e) => par_un_outil(element, 0, Err(e)),
                    Ok(()) => {
                        let liberes = outils.espace_libre(&chemins.lecteur_systeme).saturating_sub(avant);
                        if chemins.ancien_windows.is_dir() {
                            Resultat {
                                statut: if liberes > 0 { Statut::EnPartie } else { Statut::Echec },
                                erreur: Some(
                                    "Windows.old est toujours présent : relance Nettoyage de disque après un redémarrage."
                                        .to_owned(),
                                ),
                                ..par_un_outil(element, liberes, Ok(()))
                            }
                        } else {
                            par_un_outil(element, liberes, Ok(()))
                        }
                    }
                }
            }
            Genre::Miniatures => {
                let avant = mesurer_les_miniatures(&chemins.miniatures).octets;
                match outils.nettoyage_de_disque(ElementDeDisque::Miniatures) {
                    Err(e) => par_un_outil(element, 0, Err(e)),
                    Ok(()) => {
                        let liberes = avant.saturating_sub(mesurer_les_miniatures(&chemins.miniatures).octets);
                        if liberes > 0 || avant == 0 {
                            par_un_outil(element, liberes, Ok(()))
                        } else {
                            par_un_outil(element, 0, Err("Nettoyage de disque n'a rien libéré.".to_owned()))
                        }
                    }
                }
            }
        });
    }
    progression(choisis.len(), choisis.len(), "Terminé");
    resultats
}

/// Supprime des fichiers nommés un par un (jamais un lien) : le fichier de vidage de la mémoire.
fn supprimer_des_fichiers(fichiers: &[PathBuf]) -> Bilan {
    somme(fichiers.iter().filter_map(|f| {
        let m = std::fs::symlink_metadata(f).ok()?;
        if !m.is_file() {
            return None;
        }
        Some(if std::fs::remove_file(f).is_ok() {
            Bilan {
                octets: m.len(),
                fichiers: 1,
                ignores: 0,
            }
        } else {
            Bilan {
                octets: 0,
                fichiers: 0,
                ignores: 1,
            }
        })
    }))
}

/// Le pourcentage d'une ligne de progression de DISM : « [=====      10.0%      ] ».
#[must_use]
pub fn pourcentage_de_dism(ligne: &str) -> Option<f64> {
    let fin = ligne.find('%')?;
    let avant = ligne.get(..fin)?;
    let debut = avant
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .map_or(0, |p| p + 1);
    let valeur: f64 = avant.get(debut..)?.replace(',', ".").parse().ok()?;
    (0.0..=100.0).contains(&valeur).then_some(valeur)
}

/// « 1,2 Go », « 350 Mo », « 12 Ko ».
#[must_use]
pub fn taille(octets: u64) -> String {
    const KO: u64 = 1 << 10;
    const MO: u64 = 1 << 20;
    const GO: u64 = 1 << 30;
    #[allow(clippy::cast_precision_loss)]
    let en = |diviseur: u64| octets as f64 / diviseur as f64;
    match octets {
        o if o >= GO => format!("{:.1} Go", en(GO)).replace('.', ","),
        o if o >= MO => format!("{:.0} Mo", en(MO)),
        o if o >= KO => format!("{:.0} Ko", en(KO)),
        o => format!("{o} o"),
    }
}

/// Le rapport texte d'un nettoyage, rangé dans `Rapports`.
#[must_use]
pub fn rapport(resultats: &[Resultat], quand: &str, ordinateur: &str) -> String {
    let mut r = String::new();
    let _ = writeln!(r, "Aria Cockpit — nettoyage du {quand} — {ordinateur}\n");
    let _ = writeln!(r, "== NETTOYAGE ==");
    for res in resultats {
        let statut = match res.statut {
            Statut::Fait => "[✓] nettoyé",
            Statut::EnPartie => "[~] en partie",
            Statut::Echec => "[X] échec",
        };
        let mut detail = format!(" : {} libérés", taille(res.liberes));
        if res.fichiers > 0 {
            let _ = write!(detail, ", {} fichier(s)", res.fichiers);
        }
        if res.ignores > 0 {
            let _ = write!(detail, ", {} ignoré(s) (en cours d'utilisation)", res.ignores);
        }
        let _ = writeln!(r, "  {statut:<18} {}{detail}", res.titre);
        if let Some(erreur) = &res.erreur {
            let _ = writeln!(r, "  {:<18} ↳ {erreur}", "");
        }
    }
    let liberes: u64 = resultats.iter().map(|x| x.liberes).sum();
    let faits = resultats
        .iter()
        .filter(|x| matches!(x.statut, Statut::Fait | Statut::EnPartie))
        .count();
    let echecs = resultats.iter().filter(|x| x.statut == Statut::Echec).count();
    let _ = writeln!(
        r,
        "\nBilan : {} libérés · {faits} élément(s) nettoyé(s) · {echecs} échec(s)",
        taille(liberes)
    );
    r
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;

    use super::*;

    #[derive(Default)]
    struct FauxOutils {
        appels: RefCell<Vec<String>>,
        libre: Cell<u64>,
        refuse_dism: bool,
    }

    impl Outils for FauxOutils {
        fn vider_la_distribution(&self) -> Result<(), String> {
            self.appels.borrow_mut().push("distribution".to_owned());
            Ok(())
        }

        fn nettoyer_les_composants(&self, progression: &mut dyn FnMut(f64)) -> Result<(), String> {
            self.appels.borrow_mut().push("dism".to_owned());
            progression(42.0);
            if self.refuse_dism {
                return Err("DISM a échoué (code 5)".to_owned());
            }
            self.libre.set(self.libre.get() + 3000);
            Ok(())
        }

        fn nettoyage_de_disque(&self, element: ElementDeDisque) -> Result<(), String> {
            self.appels.borrow_mut().push(format!("{element:?}"));
            Ok(())
        }

        fn espace_libre(&self, _: &std::path::Path) -> u64 {
            self.libre.get()
        }
    }

    fn chemins(racine: &std::path::Path) -> Chemins {
        let dossier = |nom: &str| {
            let d = racine.join(nom);
            fs::create_dir_all(&d).unwrap();
            d
        };
        Chemins {
            temporaires: vec![dossier("Temp")],
            caches_de_shaders: vec![dossier("DXCache")],
            dossiers_de_plantage: vec![dossier("Minidump")],
            distribution: dossier("Cache"),
            ancien_windows: racine.join("Windows.old"),
            lecteur_systeme: racine.to_path_buf(),
            miniatures: dossier("Explorer"),
            ..Chemins::default()
        }
    }

    fn element(genre: Genre, octets: Option<u64>) -> Element {
        Element {
            genre,
            titre: "x",
            description: "",
            par_defaut: false,
            octets,
            fichiers: 0,
            avertissement: None,
            long: false,
        }
    }

    #[test]
    fn l_analyse_ne_supprime_rien_et_ne_propose_windows_old_que_s_il_existe() {
        let t = tempfile::tempdir().unwrap();
        let c = chemins(t.path());
        fs::write(c.caches_de_shaders[0].join("a.bin"), vec![0_u8; 2048]).unwrap();
        fs::write(c.miniatures.join("thumbcache_256.db"), vec![0_u8; 4096]).unwrap();
        fs::write(c.miniatures.join("iconcache_32.db"), vec![0_u8; 999]).unwrap();
        let elements = analyser(&c, SystemTime::now());
        assert_eq!(elements.len(), 7);
        let octets = |g| elements.iter().find(|e| e.genre == g).and_then(|e| e.octets);
        assert_eq!(octets(Genre::Caches), Some(2048));
        // Le cache vient d'être créé : il n'est pas ancien.
        assert_eq!(octets(Genre::CachesAnciens), Some(0));
        assert_eq!(
            octets(Genre::Miniatures),
            Some(4096),
            "seuls les thumbcache comptent"
        );
        assert_eq!(octets(Genre::Composants), None);
        assert!(c.caches_de_shaders[0].join("a.bin").exists());
        fs::create_dir_all(&c.ancien_windows).unwrap();
        assert!(
            analyser(&c, SystemTime::now())
                .iter()
                .any(|e| e.genre == Genre::AncienWindows)
        );
        // Les éléments recommandés sont ceux de la 0.30.
        let par_defaut: Vec<Genre> = elements
            .iter()
            .filter(|e| e.par_defaut)
            .map(|e| e.genre)
            .collect();
        assert_eq!(
            par_defaut,
            [Genre::FichiersTemporaires, Genre::Distribution, Genre::Composants]
        );
    }

    #[test]
    fn les_caches_anciens_ne_sont_pas_comptes_deux_fois() {
        let anciens = element(Genre::CachesAnciens, Some(100));
        let tous = element(Genre::Caches, Some(500));
        assert_eq!(a_recuperer(&[anciens.clone(), tous.clone()]), 500);
        assert_eq!(a_recuperer(std::slice::from_ref(&anciens)), 100);
        assert_eq!(a_recuperer(&[element(Genre::Composants, None), tous]), 500);
    }

    #[test]
    fn le_nettoyage_vide_les_dossiers_choisis_et_laisse_les_autres() {
        let t = tempfile::tempdir().unwrap();
        let c = chemins(t.path());
        fs::write(c.caches_de_shaders[0].join("a.bin"), vec![0_u8; 2048]).unwrap();
        fs::write(c.dossiers_de_plantage[0].join("m.dmp"), vec![0_u8; 10]).unwrap();
        let outils = FauxOutils::default();
        let choisis = vec![element(Genre::Caches, Some(2048))];
        let mut etapes = Vec::new();
        let r = nettoyer(
            &c,
            &outils,
            &choisis,
            SystemTime::now(),
            &mut |f, t, x| etapes.push((f, t, x.to_owned())),
            &|| false,
        );
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].statut, r[0].liberes, r[0].fichiers),
            (Statut::Fait, 2048, 1)
        );
        assert!(!c.caches_de_shaders[0].join("a.bin").exists());
        assert!(
            c.dossiers_de_plantage[0].join("m.dmp").exists(),
            "ce qui n'est pas choisi n'est pas touché"
        );
        assert_eq!(etapes.last().map(|e| (e.0, e.1)), Some((1, 1)));
    }

    #[test]
    fn dism_refuse_n_arrete_pas_les_autres_et_dit_pourquoi() {
        let t = tempfile::tempdir().unwrap();
        let c = chemins(t.path());
        fs::write(c.temporaires[0].join("a.tmp"), "x").unwrap();
        let outils = FauxOutils {
            refuse_dism: true,
            ..FauxOutils::default()
        };
        let choisis = vec![
            element(Genre::Composants, None),
            element(Genre::Distribution, Some(0)),
        ];
        let mut pourcents = Vec::new();
        let r = nettoyer(
            &c,
            &outils,
            &choisis,
            SystemTime::now(),
            &mut |_, _, x| pourcents.push(x.to_owned()),
            &|| false,
        );
        assert_eq!((r[0].statut, r[1].statut), (Statut::Echec, Statut::Fait));
        assert_eq!(r[0].erreur.as_deref(), Some("DISM a échoué (code 5)"));
        assert_eq!(*outils.appels.borrow(), ["dism", "distribution"]);
        assert!(pourcents.iter().any(|x| x.contains("42 %")), "{pourcents:?}");
    }

    #[test]
    fn dism_libere_ce_que_l_espace_libre_gagne_et_l_annulation_arrete_avant_l_element_suivant() {
        let t = tempfile::tempdir().unwrap();
        let c = chemins(t.path());
        let outils = FauxOutils::default();
        let choisis = vec![
            element(Genre::Composants, None),
            element(Genre::Distribution, Some(0)),
        ];
        let compte = Cell::new(0);
        let r = nettoyer(
            &c,
            &outils,
            &choisis,
            SystemTime::now(),
            &mut |_, _, _| {},
            &|| {
                compte.set(compte.get() + 1);
                compte.get() > 1
            },
        );
        assert_eq!(r.len(), 1, "annulé avant le second");
        assert_eq!(r[0].liberes, 3000);
    }

    #[test]
    fn un_dossier_de_plantage_vide_n_est_pas_un_echec_et_un_fichier_ouvert_l_est() {
        let t = tempfile::tempdir().unwrap();
        let c = chemins(t.path());
        let outils = FauxOutils::default();
        let r = nettoyer(
            &c,
            &outils,
            &[element(Genre::Plantages, Some(0))],
            SystemTime::now(),
            &mut |_, _, _| {},
            &|| false,
        );
        assert_eq!(r[0].statut, Statut::Fait);
        let ouvert = c.dossiers_de_plantage[0].join("ouvert.dmp");
        fs::write(&ouvert, "x").unwrap();
        // Ouvert comme le fait un programme qui s'en sert : la suppression est refusée.
        let _tenu = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::File::options()
                .read(true)
                .share_mode(1)
                .open(&ouvert)
                .unwrap()
        };
        let r = nettoyer(
            &c,
            &outils,
            &[element(Genre::Plantages, Some(1))],
            SystemTime::now(),
            &mut |_, _, _| {},
            &|| false,
        );
        assert_eq!(r[0].statut, Statut::Echec);
        assert!(
            r[0].erreur
                .as_deref()
                .is_some_and(|e| e.contains("en cours d'utilisation"))
        );
    }

    #[test]
    fn le_pourcentage_de_dism_se_lit() {
        assert_eq!(
            pourcentage_de_dism("[=====                      10.0%                           ]"),
            Some(10.0)
        );
        assert_eq!(
            pourcentage_de_dism("[==========================100.0%==========================]"),
            Some(100.0)
        );
        assert_eq!(pourcentage_de_dism("[==  3,5%  ]"), Some(3.5));
        assert_eq!(
            pourcentage_de_dism("Deployment Image Servicing and Management tool"),
            None
        );
        assert_eq!(pourcentage_de_dism("250 %"), None);
    }

    #[test]
    fn les_tailles_et_le_rapport_se_lisent() {
        assert_eq!(taille(512), "512 o");
        assert_eq!(taille(12 * 1024), "12 Ko");
        assert_eq!(taille(350 * 1024 * 1024), "350 Mo");
        assert_eq!(taille(1_288_490_189), "1,2 Go");
        let resultats = vec![
            Resultat {
                genre: Genre::Caches,
                titre: "Caches de shaders",
                statut: Statut::EnPartie,
                liberes: 2 * 1024 * 1024,
                fichiers: 3,
                ignores: 1,
                erreur: None,
            },
            Resultat {
                genre: Genre::Composants,
                titre: "Composants",
                statut: Statut::Echec,
                liberes: 0,
                fichiers: 0,
                ignores: 0,
                erreur: Some("DISM a échoué".to_owned()),
            },
        ];
        let texte = rapport(&resultats, "11/12/2026 à 22:00:00", "PC");
        for attendu in [
            "== NETTOYAGE ==",
            "[~] en partie",
            "2 Mo libérés, 3 fichier(s), 1 ignoré(s) (en cours d'utilisation)",
            "↳ DISM a échoué",
            "Bilan : 2 Mo libérés · 1 élément(s) nettoyé(s) · 1 échec(s)",
        ] {
            assert!(texte.contains(attendu), "manque : {attendu}\n{texte}");
        }
    }

    #[test]
    fn la_part_de_windows_ne_sort_jamais_du_dossier_de_windows() {
        let profil = Path::new(r"C:\Users\x");
        let chemins = Chemins {
            temporaires: vec![
                profil.join(r"AppData\Local\Temp"),
                PathBuf::from(r"C:\WINDOWS\Temp"),
                PathBuf::from(r"D:\Temp deplace"),
            ],
            caches_de_shaders: vec![profil.join(r"AppData\Local\D3DSCache")],
            dossiers_de_plantage: vec![PathBuf::from(r"C:\Windows\Minidump"), profil.join("CrashDumps")],
            fichiers_de_plantage: vec![PathBuf::from(r"C:\Windows\MEMORY.DMP")],
            ..Chemins::default()
        };
        let (compte, systeme) = chemins.separes(Path::new(r"C:\Windows"));
        assert_eq!(systeme.temporaires, [PathBuf::from(r"C:\WINDOWS\Temp")]);
        assert_eq!(compte.temporaires.len(), 2);
        assert!(systeme.caches_de_shaders.is_empty());
        assert!(compte.fichiers_de_plantage.is_empty());
        assert_eq!(
            systeme.dossiers_de_plantage,
            [PathBuf::from(r"C:\Windows\Minidump")]
        );
        assert_eq!(compte.dossiers_de_plantage, [profil.join("CrashDumps")]);
    }
}
