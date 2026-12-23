//! Chercher dans une analyse : par nom, taille, date et type. L'arbre ne garde pas les fichiers un par un : les dossiers
//! qu'il connaît sont relus en parallèle, avec les filtres de l'analyse. Lecture seule, arrêt à tout moment.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use regex::Regex;
use serde::Deserialize;

use crate::analyse::OUVRIERS;
use crate::arbre::{Arbre, Id};
use crate::filtre::{Filtre, compiler, minuscules, motifs, suit};
use crate::lecture::{Element, Genre, Lecteur};
use crate::releve::{extension, famille, famille_connue};

/// Combien de résultats sont gardés : les plus lourds. Les autres sont comptés.
pub const TROUVES: usize = 10_000;

/// Ce que l'on cherche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quoi {
    #[default]
    Fichiers,
    Dossiers,
    Tout,
}

/// Les critères tels que la page les envoie. Un critère vide, ou à zéro, ne restreint rien.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Criteres {
    /// Des noms séparés par « ; ». Avec un joker, le nom entier doit suivre ; sans, il suffit qu'il contienne le texte.
    pub nom: String,
    /// `nom` est une expression régulière.
    pub expression: bool,
    pub quoi: Quoi,
    /// En octets, bornes comprises.
    pub taille_min: u64,
    pub taille_max: u64,
    /// En secondes Unix, bornes comprises.
    pub modifie_min: i64,
    pub modifie_max: i64,
    /// Des familles de types (« Vidéos »…) : elles ne valent que pour des fichiers.
    pub familles: Vec<String>,
}

/// Les critères vérifiés, prêts pour la recherche.
#[derive(Debug, Clone)]
pub struct Recherche {
    motifs: Vec<Vec<char>>,
    expression: Option<Regex>,
    quoi: Quoi,
    taille_min: u64,
    taille_max: u64,
    /// Les deux dates, ou rien si elles sont libres : un fichier sans date ne répond alors à aucune.
    modifie: Option<(i64, i64)>,
    familles: Vec<&'static str>,
}

impl Criteres {
    /// Vérifie les critères.
    ///
    /// # Errors
    /// Un nom qui contient un chemin, une expression fausse, des bornes à l'envers : le message dit quoi corriger.
    pub fn preparer(&self) -> Result<Recherche, String> {
        let borne = |max: u64| if max == 0 { u64::MAX } else { max };
        if borne(self.taille_max) < self.taille_min {
            return Err("La taille maximum est plus petite que la taille minimum.".to_owned());
        }
        let (debut, fin) = (self.modifie_min.max(0), self.modifie_max.max(0));
        let fin_ou_jamais = if fin == 0 { i64::MAX } else { fin };
        if fin_ou_jamais < debut {
            return Err("La période finit avant de commencer.".to_owned());
        }
        let nom = self.nom.trim();
        let (motifs, expression) = if self.expression {
            let expression = (!nom.is_empty()).then(|| compiler(nom)).transpose()?;
            (Vec::new(), expression)
        } else {
            let mut motifs = motifs(nom.split(';'))?;
            for m in &mut motifs {
                if !m.contains(&'*') && !m.contains(&'?') {
                    m.insert(0, '*');
                    m.push('*');
                }
            }
            (motifs, None)
        };
        let familles = self
            .familles
            .iter()
            .map(|f| famille_connue(f).ok_or_else(|| "Ce type de fichiers n'existe pas.".to_owned()))
            .collect::<Result<_, _>>()?;
        Ok(Recherche {
            motifs,
            expression,
            quoi: self.quoi,
            taille_min: self.taille_min,
            taille_max: borne(self.taille_max),
            modifie: (debut > 0 || fin > 0).then_some((debut.max(1), fin_ou_jamais)),
            familles,
        })
    }
}

impl Recherche {
    fn accepte(&self, nom: &[u16], taille: u64, modifie: i64) -> bool {
        (self.taille_min..=self.taille_max).contains(&taille)
            && self
                .modifie
                .is_none_or(|(debut, fin)| (debut..=fin).contains(&modifie))
            && self.accepte_le_nom(nom)
    }

    fn accepte_le_nom(&self, nom: &[u16]) -> bool {
        if let Some(expression) = &self.expression {
            return expression.is_match(&String::from_utf16_lossy(nom));
        }
        self.motifs.is_empty() || {
            let nom = minuscules(nom);
            self.motifs.iter().any(|m| suit(m, &nom))
        }
    }

    /// `ext` sert de brouillon, réécrit à chaque fichier.
    fn accepte_le_fichier(&self, e: &Element<'_>, ext: &mut String) -> bool {
        self.accepte(e.nom, e.taille, e.modifie)
            && (self.familles.is_empty() || {
                extension(e.nom, ext);
                self.familles.contains(&famille(ext))
            })
    }
}

/// Un élément trouvé. L'ordre des champs fait le classement : la taille réelle d'abord.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Trouve {
    pub taille: u64,
    pub place: u64,
    pub modifie: i64,
    /// Le dossier trouvé, ou celui qui contient le fichier.
    pub dossier: Id,
    pub fichier: bool,
    pub nom: Box<[u16]>,
}

/// Où en est une recherche, lu pendant qu'elle tourne.
#[derive(Debug, Default)]
pub struct Suivi {
    /// Les dossiers à relire, et ceux qui l'ont été.
    pub dossiers: AtomicU64,
    pub lus: AtomicU64,
    pub trouves: AtomicU64,
}

/// Ce qu'une recherche rend, même arrêtée.
#[derive(Debug, Default)]
pub struct Resultat {
    /// Les plus lourds, le plus lourd d'abord.
    pub trouves: Vec<Trouve>,
    /// Tout ce qui répond aux critères, au-delà de ceux qui sont gardés.
    pub nombre: u64,
    /// Ce que tout cela pèse. Ce qui est dans un dossier trouvé ne se compte qu'avec lui.
    pub taille: u64,
    pub place: u64,
    /// Les dossiers qui n'ont pas pu être relus.
    pub illisibles: u64,
}

/// Ce qu'un ouvrier a trouvé.
struct Recolte {
    limite: usize,
    /// Le plus léger des retenus en tête, pour l'écarter vite.
    tas: BinaryHeap<Reverse<Trouve>>,
    nombre: u64,
    taille: u64,
    place: u64,
    illisibles: u64,
}

impl Recolte {
    fn nouvelle(limite: usize) -> Self {
        Self {
            limite,
            tas: BinaryHeap::new(),
            nombre: 0,
            taille: 0,
            place: 0,
            illisibles: 0,
        }
    }

    /// `compris` : déjà dans un dossier trouvé, son poids ne s'ajoute pas.
    fn ajouter(&mut self, trouve: Trouve, compris: bool) {
        self.nombre += 1;
        if !compris {
            self.taille = self.taille.saturating_add(trouve.taille);
            self.place = self.place.saturating_add(trouve.place);
        }
        self.retenir(trouve);
    }

    fn retenir(&mut self, trouve: Trouve) {
        self.tas.push(Reverse(trouve));
        if self.tas.len() > self.limite {
            self.tas.pop();
        }
    }

    fn reunir(&mut self, autre: Self) {
        self.nombre += autre.nombre;
        self.taille = self.taille.saturating_add(autre.taille);
        self.place = self.place.saturating_add(autre.place);
        self.illisibles += autre.illisibles;
        for t in autre.tas {
            self.retenir(t.0);
        }
    }

    fn finir(self) -> Resultat {
        Resultat {
            // Rangés à l'envers par `Reverse` : le plus lourd vient d'abord.
            trouves: self.tas.into_sorted_vec().into_iter().map(|t| t.0).collect(),
            nombre: self.nombre,
            taille: self.taille,
            place: self.place,
            illisibles: self.illisibles,
        }
    }
}

/// Cherche dans un dossier de l'analyse et tout ce qu'il contient. Ne rend la main qu'une fois tout lu, ou `arret` levé.
#[must_use]
pub fn chercher(
    arbre: &Arbre,
    dossier: Id,
    filtre: &Filtre,
    recherche: &Recherche,
    suivi: &Suivi,
    arret: &AtomicBool,
) -> Resultat {
    let mut recolte = Recolte::nouvelle(TROUVES);
    let a_lire = parcourir(arbre, dossier, recherche, &mut recolte);
    let compte = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    suivi.dossiers.store(compte(a_lire.len()), Ordering::Relaxed);
    suivi.trouves.store(recolte.nombre, Ordering::Relaxed);
    let prochain = AtomicUsize::new(0);
    std::thread::scope(|fils| {
        let ouvriers: Vec<_> = (0..OUVRIERS.min(a_lire.len()))
            .map(|_| {
                fils.spawn(|| {
                    let mut sienne = Recolte::nouvelle(TROUVES);
                    let mut lecteur = Lecteur::default();
                    let mut ext = String::new();
                    while !arret.load(Ordering::Relaxed)
                        && let Some((id, compris)) = a_lire.get(prochain.fetch_add(1, Ordering::Relaxed))
                    {
                        // « Ce PC » n'est pas un dossier : il n'a pas de chemin.
                        if let Some(chemin) = arbre.chemin(*id) {
                            let avant = sienne.nombre;
                            let lu = lecteur.lire(&chemin, &mut |e| {
                                if e.genre == Genre::Fichier
                                    && filtre.garde_le_fichier(&e)
                                    && recherche.accepte_le_fichier(&e, &mut ext)
                                {
                                    sienne.ajouter(fichier(*id, &e), *compris);
                                }
                            });
                            sienne.illisibles += u64::from(lu.is_err());
                            suivi.trouves.fetch_add(sienne.nombre - avant, Ordering::Relaxed);
                        }
                        suivi.lus.fetch_add(1, Ordering::Relaxed);
                    }
                    sienne
                })
            })
            .collect();
        for ouvrier in ouvriers {
            match ouvrier.join() {
                Ok(sienne) => recolte.reunir(sienne),
                Err(panique) => std::panic::resume_unwind(panique),
            }
        }
    });
    recolte.finir()
}

fn fichier(dossier: Id, e: &Element<'_>) -> Trouve {
    Trouve {
        taille: e.taille,
        place: e.place,
        modifie: e.modifie,
        dossier,
        fichier: true,
        nom: e.nom.into(),
    }
}

/// Récolte les dossiers qui répondent aux critères, sans rien lire sur le disque, et rend ceux dont il faut relire les
/// fichiers, chacun avec ce qu'il en est de son poids : déjà compté avec un dossier trouvé, ou non.
fn parcourir(arbre: &Arbre, depart: Id, recherche: &Recherche, recolte: &mut Recolte) -> Vec<(Id, bool)> {
    // Un type de fichiers est demandé : aucun dossier n'en est un.
    let dossiers = recherche.quoi != Quoi::Fichiers && recherche.familles.is_empty();
    let mut a_lire = Vec::new();
    let mut pile = vec![(depart, false)];
    while let Some((id, mut compris)) = pile.pop() {
        if dossiers
            && id != depart
            && let Some(trouve) = arbre.trouve(id)
            && recherche.accepte(&trouve.nom, trouve.taille, trouve.modifie)
        {
            recolte.ajouter(trouve, compris);
            compris = true;
        }
        if recherche.quoi != Quoi::Dossiers {
            a_lire.push((id, compris));
        }
        pile.extend(arbre.enfants(id).map(|e| (e, compris)));
    }
    a_lire
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyse::{Cible, Compteurs, analyser, maintenant};
    use crate::arbre::RACINE;
    use crate::filtre::Filtres;
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    const JOUR: u64 = 86_400;

    fn ecrire(chemin: &Path, octets: usize, jours: u64) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, vec![0_u8; octets]).unwrap();
        let date = SystemTime::now() - Duration::from_secs(jours * JOUR);
        fs::File::options()
            .write(true)
            .open(chemin)
            .unwrap()
            .set_modified(date)
            .unwrap();
    }

    fn exemple() -> tempfile::TempDir {
        let r = tempfile::tempdir().unwrap();
        ecrire(&r.path().join("Film.MKV"), 5000, 400);
        ecrire(&r.path().join("notes.txt"), 10, 1);
        ecrire(&r.path().join("Vacances").join("IMG_0042.jpg"), 3000, 100);
        ecrire(&r.path().join("Vacances").join("IMG_0043.png"), 2000, 50);
        ecrire(
            &r.path().join("Vacances").join("été").join("vacances.zip"),
            1000,
            10,
        );
        fs::create_dir(r.path().join("Vide")).unwrap();
        r
    }

    fn analyse(dossier: &Path, filtre: &Filtre) -> Arbre {
        let chemin: Vec<u16> = dossier.as_os_str().encode_wide().collect();
        analyser(
            Cible::Dossier(&chemin),
            filtre,
            &Compteurs::default(),
            &AtomicBool::new(false),
        )
        .0
    }

    fn resultat(arbre: &Arbre, dossier: Id, criteres: &Criteres) -> Resultat {
        chercher(
            arbre,
            dossier,
            &Filtre::default(),
            &criteres.preparer().unwrap(),
            &Suivi::default(),
            &AtomicBool::new(false),
        )
    }

    fn noms(r: &Resultat) -> Vec<String> {
        r.trouves
            .iter()
            .map(|t| String::from_utf16_lossy(&t.nom))
            .collect()
    }

    fn nomme(nom: &str) -> Criteres {
        Criteres {
            nom: nom.to_owned(),
            ..Criteres::default()
        }
    }

    #[test]
    fn le_nom_se_cherche_par_morceau_par_joker_ou_par_expression() {
        let r = exemple();
        let arbre = analyse(r.path(), &Filtre::default());
        let trouves = |criteres: &Criteres| noms(&resultat(&arbre, RACINE, criteres));
        assert_eq!(trouves(&nomme("film")), ["Film.MKV"]);
        assert_eq!(trouves(&nomme("*.mkv ; img_????.*")).len(), 3);
        assert_eq!(trouves(&nomme("img_*")), ["IMG_0042.jpg", "IMG_0043.png"]);
        // Avec un joker, le nom entier compte.
        assert!(trouves(&nomme("*.mk ; ?mg")).is_empty());
        assert_eq!(trouves(&nomme(" ; ")).len(), 5, "aucun nom : tout répond");
        let expression = |nom: &str| Criteres {
            expression: true,
            ..nomme(nom)
        };
        assert_eq!(trouves(&expression(r"^img_\d+3")), ["IMG_0043.png"]);
        assert_eq!(trouves(&expression("")).len(), 5);
    }

    #[test]
    fn la_taille_la_date_et_le_type_restreignent() {
        let r = exemple();
        let arbre = analyse(r.path(), &Filtre::default());
        let trouves = |criteres: &Criteres| noms(&resultat(&arbre, RACINE, criteres));
        let taille = Criteres {
            taille_min: 2000,
            taille_max: 3000,
            ..Criteres::default()
        };
        assert_eq!(
            trouves(&taille),
            ["IMG_0042.jpg", "IMG_0043.png"],
            "bornes comprises"
        );
        let il_y_a = |jours: i64| maintenant() - jours * 86_400;
        let periode = Criteres {
            modifie_min: il_y_a(120),
            modifie_max: il_y_a(20),
            ..Criteres::default()
        };
        assert_eq!(trouves(&periode), ["IMG_0042.jpg", "IMG_0043.png"]);
        let avant = Criteres {
            modifie_max: il_y_a(365),
            ..Criteres::default()
        };
        assert_eq!(trouves(&avant), ["Film.MKV"]);
        let types = Criteres {
            familles: vec!["Images".to_owned(), "Archives".to_owned()],
            quoi: Quoi::Tout,
            ..Criteres::default()
        };
        assert_eq!(trouves(&types), ["IMG_0042.jpg", "IMG_0043.png", "vacances.zip"]);
    }

    #[test]
    fn un_fichier_sans_date_ne_repond_a_aucune_periode() {
        let recherche = |min, max| {
            Criteres {
                modifie_min: min,
                modifie_max: max,
                ..Criteres::default()
            }
            .preparer()
            .unwrap()
        };
        assert!(recherche(0, 0).accepte(&[], 1, 0));
        assert!(!recherche(0, 100).accepte(&[], 1, 0));
        assert!(!recherche(5, 0).accepte(&[], 1, 0));
    }

    #[test]
    fn un_dossier_se_trouve_et_son_contenu_ne_pese_qu_une_fois() {
        let r = exemple();
        let arbre = analyse(r.path(), &Filtre::default());
        let dossiers = resultat(
            &arbre,
            RACINE,
            &Criteres {
                quoi: Quoi::Dossiers,
                ..nomme("vacances;été")
            },
        );
        assert_eq!(noms(&dossiers), ["Vacances", "été"]);
        assert_eq!((dossiers.nombre, dossiers.taille), (2, 6000));
        let tout = resultat(
            &arbre,
            RACINE,
            &Criteres {
                quoi: Quoi::Tout,
                ..nomme("vacances")
            },
        );
        assert_eq!(noms(&tout), ["Vacances", "vacances.zip"]);
        assert_eq!((tout.nombre, tout.taille), (2, 6000));
        // Cherché depuis un dossier, il ne se trouve pas lui-même.
        let vacances = dossiers.trouves[0].dossier;
        let dedans = resultat(
            &arbre,
            vacances,
            &Criteres {
                quoi: Quoi::Tout,
                ..nomme("vacances")
            },
        );
        assert_eq!(noms(&dedans), ["vacances.zip"]);
        assert_eq!(dedans.taille, 1000);
        assert_eq!(arbre.parent(dedans.trouves[0].dossier), Some(vacances));
    }

    #[test]
    fn les_filtres_de_l_analyse_valent_pour_la_recherche() {
        let r = exemple();
        let filtre = Filtres {
            exclure: vec!["*.png".to_owned(), "été".to_owned()],
            ..Filtres::default()
        }
        .preparer(maintenant())
        .unwrap();
        let arbre = analyse(r.path(), &filtre);
        let trouve = chercher(
            &arbre,
            RACINE,
            &filtre,
            &Criteres::default().preparer().unwrap(),
            &Suivi::default(),
            &AtomicBool::new(false),
        );
        assert_eq!(noms(&trouve), ["Film.MKV", "IMG_0042.jpg", "notes.txt"]);
    }

    #[test]
    fn arretee_ou_devant_un_dossier_disparu_la_recherche_finit() {
        let r = exemple();
        let arbre = analyse(r.path(), &Filtre::default());
        let recherche = Criteres::default().preparer().unwrap();
        let suivi = Suivi::default();
        let arretee = chercher(
            &arbre,
            RACINE,
            &Filtre::default(),
            &recherche,
            &suivi,
            &AtomicBool::new(true),
        );
        assert_eq!((arretee.nombre, suivi.lus.into_inner()), (0, 0));
        fs::remove_dir_all(r.path().join("Vacances")).unwrap();
        let suivi = Suivi::default();
        let reste = chercher(
            &arbre,
            RACINE,
            &Filtre::default(),
            &recherche,
            &suivi,
            &AtomicBool::new(false),
        );
        assert_eq!((reste.nombre, reste.illisibles), (2, 2));
        assert_eq!(suivi.lus.into_inner(), suivi.dossiers.into_inner());
        assert_eq!(suivi.trouves.into_inner(), 2);
    }

    #[test]
    fn au_dela_de_la_limite_les_plus_lourds_restent() {
        let trouve = |taille: u64| Trouve {
            taille,
            place: taille,
            modifie: 0,
            dossier: 0,
            fichier: true,
            nom: Box::default(),
        };
        let mut recolte = Recolte::nouvelle(3);
        let mut autre = Recolte::nouvelle(3);
        for taille in [1, 9, 4, 7] {
            recolte.ajouter(trouve(taille), false);
            autre.ajouter(trouve(taille + 1), false);
        }
        recolte.reunir(autre);
        let r = recolte.finir();
        assert_eq!(r.trouves.iter().map(|t| t.taille).collect::<Vec<_>>(), [10, 9, 8]);
        assert_eq!((r.nombre, r.taille), (8, 46));
    }

    #[test]
    fn une_demande_fausse_dit_quoi_corriger() {
        let erreur = |c: Criteres| c.preparer().unwrap_err();
        assert!(
            erreur(Criteres {
                expression: true,
                ..nomme("(a")
            })
            .contains("parenthèse n'est pas fermée")
        );
        assert!(erreur(nomme(r"C:\Windows")).contains("pas un chemin"));
        assert!(erreur(nomme(&"a;".repeat(101))).contains("Trop de noms"));
        assert!(
            erreur(Criteres {
                taille_min: 2,
                taille_max: 1,
                ..Criteres::default()
            })
            .contains("taille maximum")
        );
        assert!(
            erreur(Criteres {
                modifie_min: 2,
                modifie_max: 1,
                ..Criteres::default()
            })
            .contains("période")
        );
        assert!(
            erreur(Criteres {
                familles: vec!["Rien".to_owned()],
                ..Criteres::default()
            })
            .contains("type")
        );
    }
}
