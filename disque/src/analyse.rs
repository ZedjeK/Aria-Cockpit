//! L'analyse : parcourt des dossiers en parallèle et remplit l'[`Arbre`]. Lecture seule, arrêt à tout moment ; ce qui a
//! été lu avant l'arrêt reste consultable.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};

use crate::arbre::{Arbre, Directs, Id, Noms, RACINE};
use crate::filtre::Filtre;
use crate::lecture::{Element, Genre, Lecteur};
use crate::releve::Releve;

/// Où en est une analyse, lu pendant qu'elle tourne.
#[derive(Debug, Default)]
pub struct Compteurs {
    pub fichiers: AtomicU64,
    pub dossiers: AtomicU64,
    pub taille: AtomicU64,
    pub place: AtomicU64,
    pub illisibles: AtomicU64,
}

/// Ce qu'on analyse.
#[derive(Debug, Clone, Copy)]
pub enum Cible<'a> {
    /// Un dossier, ou la racine d'un disque.
    Dossier(&'a [u16]),
    /// Plusieurs disques, réunis sous un nom qui n'est pas un chemin.
    Disques { nom: &'a [u16], racines: &'a [Vec<u16>] },
}

/// L'arbre et ce qui reste à lire, sous un même verrou.
struct Chantier {
    arbre: Arbre,
    /// Une pile par disque : un disque lent ne retient pas les autres.
    piles: Vec<Vec<Id>>,
    /// Les dossiers en attente ou en cours de lecture. À zéro, l'analyse est finie.
    restants: usize,
}

impl Chantier {
    /// Le prochain dossier à lire, d'abord sur le disque de cet ouvrier, avec le rang de sa pile et son chemin.
    fn prendre(&mut self, rang: usize) -> Option<(usize, Id, Vec<u16>)> {
        let nombre = self.piles.len();
        for decalage in 0..nombre {
            let pile = (rang + decalage) % nombre;
            if let Some(id) = self.piles.get_mut(pile).and_then(Vec::pop) {
                return Some((pile, id, self.arbre.chemin(id).unwrap_or_default()));
            }
        }
        None
    }
}

/// Le nombre de dossiers lus en même temps. Mesuré sur 430 000 dossiers, dossiers déjà en mémoire et 20 processeurs :
/// 4 lectures prennent 10,5 s, 8 en prennent 7,3, 32 pas moins de 6,7 pour moitié plus de processeur.
pub(crate) const OUVRIERS: usize = 8;

/// Maintenant, en secondes Unix : la date dont une analyse compte l'âge des fichiers.
#[must_use]
pub fn maintenant() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// Analyse la cible et rend son arbre, totaux faits, avec ce qu'elle a relevé des fichiers. Ne rend la main qu'une fois
/// tout lu, ou `arret` levé.
#[must_use]
pub fn analyser(
    cible: Cible<'_>,
    filtre: &Filtre,
    compteurs: &Compteurs,
    arret: &AtomicBool,
) -> (Arbre, Releve) {
    analyser_au(cible, filtre, maintenant(), compteurs, arret)
}

/// Comme [`analyser`], l'âge des fichiers compté depuis `depart` : la date d'une autre analyse, dont celle-ci relit un
/// morceau.
#[must_use]
pub fn analyser_au(
    cible: Cible<'_>,
    filtre: &Filtre,
    depart: i64,
    compteurs: &Compteurs,
    arret: &AtomicBool,
) -> (Arbre, Releve) {
    let (arbre, piles) = match cible {
        Cible::Dossier(chemin) => (Arbre::nouveau(chemin, false), vec![vec![RACINE]]),
        Cible::Disques { nom, racines } => {
            let mut arbre = Arbre::nouveau(nom, true);
            let mut noms = Noms::default();
            for r in racines {
                noms.ajouter(r);
            }
            let disques = arbre.remplir(RACINE, Directs::default(), &noms);
            (arbre, disques.map(|id| vec![id]).collect())
        }
    };
    let chantier = Mutex::new(Chantier {
        restants: piles.len(),
        arbre,
        piles,
    });
    let du_travail = Condvar::new();
    let mut releve = Releve::nouveau(depart);
    std::thread::scope(|fils| {
        let ouvriers: Vec<_> = (0..OUVRIERS)
            .map(|rang| {
                let (chantier, du_travail) = (&chantier, &du_travail);
                fils.spawn(move || {
                    let mut releve = Releve::nouveau(depart);
                    travailler(rang, chantier, du_travail, filtre, &mut releve, compteurs, arret);
                    releve
                })
            })
            .collect();
        for ouvrier in ouvriers {
            match ouvrier.join() {
                Ok(sien) => releve.reunir(sien),
                Err(panique) => std::panic::resume_unwind(panique),
            }
        }
    });
    let mut arbre = chantier
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .arbre;
    arbre.totaliser(filtre.choisit_les_fichiers());
    (arbre, releve)
}

fn travailler(
    rang: usize,
    chantier: &Mutex<Chantier>,
    du_travail: &Condvar,
    filtre: &Filtre,
    releve: &mut Releve,
    compteurs: &Compteurs,
    arret: &AtomicBool,
) {
    let mut lecteur = Lecteur::default();
    let mut noms = Noms::default();
    loop {
        let (pile, id, chemin) = {
            let mut c = chantier.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if c.restants == 0 || arret.load(Ordering::Relaxed) {
                    // Les autres attendent peut-être un travail qui ne viendra plus.
                    du_travail.notify_all();
                    return;
                }
                if let Some(travail) = c.prendre(rang) {
                    break travail;
                }
                c = du_travail.wait(c).unwrap_or_else(PoisonError::into_inner);
            }
        };
        noms.vider();
        let directs = lire(&mut lecteur, &chemin, filtre, &mut noms, &mut |e| {
            releve.compter(id, e)
        });
        compter(compteurs, &directs, noms.nombre());
        let mut c = chantier.lock().unwrap_or_else(PoisonError::into_inner);
        let nouveaux = c.arbre.remplir(id, directs, &noms);
        c.restants = (c.restants + nouveaux.len()).saturating_sub(1);
        if let Some(p) = c.piles.get_mut(pile) {
            p.extend(nouveaux);
        }
        drop(c);
        if noms.nombre() > 0 {
            du_travail.notify_all();
        }
    }
}

/// Relit ce qu'un dossier contient directement, comme l'analyse l'avait lu.
#[must_use]
pub fn relire(chemin: &[u16], filtre: &Filtre) -> Directs {
    lire(
        &mut Lecteur::default(),
        chemin,
        filtre,
        &mut Noms::default(),
        &mut |_| {},
    )
}

/// Lit un dossier : ses fichiers sont additionnés et donnés à `compter`, ses sous-dossiers nommés dans `noms`.
fn lire(
    lecteur: &mut Lecteur,
    chemin: &[u16],
    filtre: &Filtre,
    noms: &mut Noms,
    compter: &mut dyn FnMut(&Element<'_>),
) -> Directs {
    let mut d = Directs::default();
    let lu = lecteur.lire(chemin, &mut |e: Element<'_>| match e.genre {
        Genre::Lien => d.liens = d.liens.saturating_add(1),
        Genre::Dossier if filtre.garde_le_dossier(e.nom) => noms.ajouter(e.nom),
        Genre::Fichier if filtre.garde_le_fichier(&e) => {
            d.fichiers = d.fichiers.saturating_add(1);
            d.taille = d.taille.saturating_add(e.taille);
            d.place = d.place.saturating_add(e.place);
            d.modifie = d.modifie.max(e.modifie);
            compter(&e);
        }
        Genre::Dossier | Genre::Fichier => {}
    });
    d.illisible = lu.is_err();
    d
}

fn compter(compteurs: &Compteurs, d: &Directs, sous_dossiers: usize) {
    compteurs.fichiers.fetch_add(d.fichiers.into(), Ordering::Relaxed);
    compteurs.taille.fetch_add(d.taille, Ordering::Relaxed);
    compteurs.place.fetch_add(d.place, Ordering::Relaxed);
    compteurs
        .illisibles
        .fetch_add(d.illisible.into(), Ordering::Relaxed);
    compteurs
        .dossiers
        .fetch_add(u64::try_from(sous_dossiers).unwrap_or(0), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arbre::{Colonne, GenreDeLigne, Ligne, Mesure, Tri};
    use crate::filtre::Filtres;
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const PAR_TAILLE: Tri = Tri {
        colonne: Colonne::Taille,
        inverse: false,
    };

    fn utf16(chemin: &Path) -> Vec<u16> {
        chemin.as_os_str().encode_wide().collect()
    }

    fn ecrire(chemin: &Path, octets: usize) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, vec![0_u8; octets]).unwrap();
    }

    /// Le même arbre que les tests d'Aria-Scope : 10 110 octets, 5 fichiers, 6 dossiers.
    fn exemple() -> tempfile::TempDir {
        let r = tempfile::tempdir().unwrap();
        ecrire(&r.path().join("a.bin"), 100);
        ecrire(&r.path().join("gros").join("g1"), 5000);
        ecrire(&r.path().join("gros").join("g2"), 3000);
        ecrire(
            &r.path()
                .join("gros")
                .join("profond")
                .join("x")
                .join("y")
                .join("z"),
            2000,
        );
        ecrire(&r.path().join("petit").join("p"), 10);
        fs::create_dir(r.path().join("vide")).unwrap();
        r
    }

    fn racine_de(dossier: &Path) -> Ligne {
        let arret = AtomicBool::new(false);
        analyser(
            Cible::Dossier(&utf16(dossier)),
            &Filtre::default(),
            &Compteurs::default(),
            &arret,
        )
        .0
        .ligne(RACINE)
        .unwrap()
    }

    #[test]
    fn les_totaux_et_les_compteurs_disent_la_meme_chose() {
        let r = exemple();
        let compteurs = Compteurs::default();
        let (arbre, _) = analyser(
            Cible::Dossier(&utf16(r.path())),
            &Filtre::default(),
            &compteurs,
            &AtomicBool::new(false),
        );
        let racine = arbre.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.fichiers, racine.dossiers), (10_110, 5, 6));
        assert_eq!(racine.illisibles, 0);
        assert_eq!(compteurs.taille.into_inner(), 10_110);
        assert_eq!(compteurs.fichiers.into_inner(), 5);
        assert_eq!(compteurs.dossiers.into_inner(), 6);
        let gros = &arbre
            .contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None)
            .unwrap()[0];
        assert_eq!(
            (gros.nom.as_str(), gros.taille, gros.fichiers),
            ("gros", 10_000, 3)
        );
        assert_eq!(arbre.chemin(gros.id), Some(utf16(&r.path().join("gros"))));
    }

    #[test]
    fn une_jonction_n_est_pas_suivie() {
        let r = exemple();
        // Une boucle : gros\boucle ramène à la racine. Une jonction ne demande aucun droit, un lien symbolique si.
        let boucle = r.path().join("gros").join("boucle");
        let systeme = std::env::var_os("SystemRoot").unwrap();
        let fait = std::process::Command::new(Path::new(&systeme).join(r"System32\cmd.exe"))
            .args(["/d", "/c", "mklink", "/J"])
            .args([&boucle, r.path()])
            .output()
            .unwrap();
        assert!(fait.status.success(), "{fait:?}");
        let racine = racine_de(r.path());
        assert_eq!((racine.taille, racine.liens), (10_110, 1));
        // Retirée avant le dossier : rien ne doit la suivre en effaçant.
        fs::remove_dir(boucle).unwrap();
    }

    #[test]
    fn un_chemin_de_plus_de_260_caracteres_est_lu() {
        let r = tempfile::tempdir().unwrap();
        let mut profond = std::path::PathBuf::from(format!(r"\\?\{}", r.path().display()));
        for _ in 0..6 {
            profond.push("d".repeat(80));
        }
        ecrire(&profond.join("loin.bin"), 1234);
        let racine = racine_de(r.path());
        assert_eq!((racine.taille, racine.dossiers, racine.illisibles), (1234, 6, 0));
    }

    #[test]
    fn un_dossier_qui_ne_s_ouvre_pas_est_compte_illisible() {
        let r = tempfile::tempdir().unwrap();
        let racine = racine_de(&r.path().join("absent"));
        assert_eq!((racine.illisibles, racine.taille), (1, 0));
    }

    #[test]
    fn des_milliers_d_elements_passent_par_plusieurs_lectures_du_meme_dossier() {
        let r = tempfile::tempdir().unwrap();
        for i in 0..3000 {
            fs::write(
                r.path().join(format!("fichier au nom assez long {i:05}")),
                [0_u8; 3],
            )
            .unwrap();
        }
        let racine = racine_de(r.path());
        assert_eq!((racine.fichiers, racine.taille), (3000, 9000));
    }

    #[test]
    fn plusieurs_disques_se_reunissent() {
        let (a, b) = (exemple(), exemple());
        let nom: Vec<u16> = "Ce PC".encode_utf16().collect();
        let racines = [utf16(a.path()), utf16(b.path())];
        let (arbre, _) = analyser(
            Cible::Disques {
                nom: &nom,
                racines: &racines,
            },
            &Filtre::default(),
            &Compteurs::default(),
            &AtomicBool::new(false),
        );
        let racine = arbre.ligne(RACINE).unwrap();
        assert_eq!(
            (racine.nom.as_str(), racine.taille, racine.dossiers),
            ("Ce PC", 20_220, 14)
        );
        let disques = arbre
            .contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None)
            .unwrap();
        assert!(disques.iter().all(|d| d.genre == GenreDeLigne::Dossier));
        assert_eq!(disques.len(), 2);
    }

    #[test]
    fn aucun_disque_ne_bloque_pas() {
        let (arbre, _) = analyser(
            Cible::Disques {
                nom: &[],
                racines: &[],
            },
            &Filtre::default(),
            &Compteurs::default(),
            &AtomicBool::new(false),
        );
        assert_eq!(arbre.ligne(RACINE).unwrap().dossiers, 0);
    }

    #[test]
    fn un_filtre_vaut_pour_l_arbre_et_pour_le_releve() {
        let r = exemple();
        let filtre = Filtres {
            exclure: vec!["profond".to_owned()],
            taille_min: 1000,
            ..Filtres::default()
        }
        .preparer(maintenant())
        .unwrap();
        let (arbre, releve) = analyser(
            Cible::Dossier(&utf16(r.path())),
            &filtre,
            &Compteurs::default(),
            &AtomicBool::new(false),
        );
        let racine = arbre.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.fichiers, racine.dossiers), (8000, 2, 1));
        let mut gros: Vec<_> = releve.gros().collect();
        gros.sort_by(|a, b| b.cmp(a));
        let noms: Vec<String> = gros.iter().map(|g| String::from_utf16_lossy(&g.nom)).collect();
        assert_eq!(noms, ["g1", "g2"]);
        assert_eq!(arbre.chemin(gros[0].dossier), Some(utf16(&r.path().join("gros"))));
        assert_eq!(releve.familles(Mesure::Taille)[0].part.cumul.taille, 8000);
        assert_eq!(releve.ages()[0].cumul.fichiers, 2);
    }

    /// Un dossier et un fichier partent : l'analyse corrigée dit la même chose qu'une analyse refaite.
    #[test]
    fn retirer_ce_qui_est_parti_vaut_une_nouvelle_analyse() {
        let r = exemple();
        let filtre = Filtre::default();
        let lue = |dossier: &Path, depart| {
            analyser_au(
                Cible::Dossier(&utf16(dossier)),
                &filtre,
                depart,
                &Compteurs::default(),
                &AtomicBool::new(false),
            )
        };
        let (mut arbre, mut releve) = lue(r.path(), maintenant());
        let id_de = |arbre: &Arbre, nom: &str| {
            let lignes = arbre
                .contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None)
                .unwrap();
            lignes.iter().find(|l| l.nom == nom).unwrap().id
        };
        let (gros, petit) = (id_de(&arbre, "gros"), id_de(&arbre, "petit"));

        let (_, parti) = lue(&r.path().join("gros"), releve.date());
        fs::remove_dir_all(r.path().join("gros")).unwrap();
        releve.retirer(&parti, |g| arbre.est_dans(g.dossier, gros));
        arbre.retirer(gros);
        let (_, parti) = lue(&r.path().join("petit"), releve.date());
        fs::remove_file(r.path().join("petit").join("p")).unwrap();
        releve.retirer(&parti, |g| g.dossier == petit);
        arbre.relire(petit, relire(&utf16(&r.path().join("petit")), &filtre));

        let (refaite, releve_refait) = lue(r.path(), releve.date());
        let lignes = |a: &Arbre| {
            let mut lignes = a.contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None).unwrap();
            lignes.push(a.ligne(RACINE).unwrap());
            lignes.iter_mut().for_each(|l| l.id = 0);
            lignes
        };
        assert_eq!(lignes(&arbre), lignes(&refaite));
        assert_eq!(
            releve.familles(Mesure::Taille),
            releve_refait.familles(Mesure::Taille)
        );
        assert_eq!(releve.ages(), releve_refait.ages());
        assert_eq!(releve.gros().count(), releve_refait.gros().count());
    }

    #[test]
    fn arretee_l_analyse_garde_un_resultat_lisible() {
        let r = exemple();
        let (arbre, _) = analyser(
            Cible::Dossier(&utf16(r.path())),
            &Filtre::default(),
            &Compteurs::default(),
            &AtomicBool::new(true),
        );
        assert_eq!(arbre.ligne(RACINE).unwrap().taille, 0);
        assert!(
            arbre
                .contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None)
                .unwrap()
                .is_empty()
        );
    }
}
