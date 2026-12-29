//! Le ménage de l'espace disque : met à la corbeille de Windows des dossiers et des fichiers de l'analyse, sans les
//! droits administrateur, et corrige l'analyse sans la refaire.
//!
//! La page ne donne jamais de chemin. Elle demande un aperçu par des numéros de dossiers et des noms de fichiers, que
//! Rust retrouve dans l'analyse et relit sur le disque ; puis elle ne renvoie que le numéro de cet aperçu : ce qui part
//! est ce qui a été montré. Chaque élément se revérifie juste avant de partir. Rien n'est effacé pour de bon : le module
//! « Corbeille » du socle refuse ce que Windows ne garderait pas.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use aria_coeur::corbeille::{self, Envoi, Issue};
use aria_coeur::fenetre::{Etat, taches};
use aria_disque::analyse::{Cible, Compteurs, analyser_au, relire};
use aria_disque::arbre::{GenreDeLigne, Id, Ligne, RACINE};
use aria_disque::doublons::Garde;
use aria_disque::lecture::{Element, Genre};
use aria_disque::releve::Releve;
use aria_reglages::nettoyage::taille;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::doublons::{self, Double, Tenue};
use crate::espace::{Analyse, consulter, lire_les_fichiers, milliers, reserver};
use crate::protege::Zones;

/// Le nom de la tâche (`TACHE_MENAGE`, dans espace.ts).
const TACHE: &str = "Mise à la corbeille";

/// Le plus d'éléments qu'un aperçu accepte : autant qu'une recherche en montre.
const CHOISIS_MAX: usize = 10_000;

/// Combien d'éléments l'aperçu et le bilan nomment ; les autres sont comptés.
const MONTRES_MAX: usize = 100;

/// Les éléments partent par lots : « Annuler » s'entend entre deux, et le journal reçoit une ligne par lot.
const LOTS: usize = 20;
const LOT_MIN: usize = 10;

/// Le temps entre deux nouvelles de l'avancement pendant la relecture d'une copie.
const PAS: Duration = Duration::from_millis(200);

/// Ce que la page choisit : un dossier par son numéro, un fichier par son nom dans ce dossier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(tag = "genre", rename_all = "camelCase")]
pub enum Choisi {
    Dossier { id: Id },
    Fichier { id: Id, nom: String },
}

/// Un élément prêt à partir, tel que l'aperçu l'a lu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pret {
    /// Le dossier lui-même, ou celui qui contient le fichier.
    pub(crate) dossier: Id,
    /// Le vrai nom d'un fichier ; rien pour un dossier.
    pub(crate) fichier: Option<Vec<u16>>,
    pub(crate) chemin: Vec<u16>,
    taille: u64,
    place: u64,
    modifie: i64,
    fichiers: u64,
    /// Un doublon connu : une autre copie doit rester.
    pub(crate) double: Option<Arc<Double>>,
}

impl Pret {
    fn genre(&self) -> GenreDeLigne {
        if self.fichier.is_some() {
            GenreDeLigne::Fichier
        } else {
            GenreDeLigne::Dossier
        }
    }
}

/// Un aperçu montré, qui attend l'accord de la personne.
struct Preparation {
    numero: u32,
    analyse: u32,
    prets: Vec<Pret>,
}

/// Le dernier aperçu : il ne sert qu'une fois, et le suivant le remplace.
static PREPARATION: Mutex<Option<Preparation>> = Mutex::new(None);
static NUMERO: AtomicU32 = AtomicU32::new(0);

/// Une ligne de l'aperçu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementMontre {
    genre: GenreDeLigne,
    chemin: String,
    taille: u64,
    place: u64,
}

/// Un élément qui reste à sa place, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reste {
    chemin: String,
    raison: String,
}

/// Ce qui partirait, à montrer avant de demander l'accord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Apercu {
    numero: u32,
    /// Les plus lourds d'abord, cent au plus.
    elements: Vec<ElementMontre>,
    nombre: usize,
    dossiers: usize,
    fichiers: u64,
    taille: u64,
    place: u64,
    /// Combien d'éléments choisis partent déjà avec un dossier choisi.
    compris: usize,
    /// Ce qui ne partira pas, cent au plus, et combien en tout.
    ecartes: Vec<Reste>,
    nombre_ecartes: usize,
    /// Un dossier contient peut-être plus que ce qui est compté : analyse filtrée ou arrêtée, dossier illisible.
    incomplet: bool,
    /// Combien de ces fichiers ont une copie identique, qui reste.
    doublons: usize,
}

/// Un élément parti, pour que la page le retire de ses vues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parti {
    genre: GenreDeLigne,
    dossier: Id,
    /// Le nom d'un fichier ; vide pour un dossier.
    nom: String,
    chemin: String,
    /// Windows ne dit pas l'avoir gardé dans la corbeille.
    perdu: bool,
}

/// Ce qui a été fait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanDuMenage {
    partis: Vec<Parti>,
    taille: u64,
    place: u64,
    /// Ce qui est resté à sa place, cent au plus, et combien en tout.
    restes: Vec<Reste>,
    nombre_restes: usize,
    annule: bool,
    /// La racine de l'analyse, corrigée.
    racine: Ligne,
}

/// Prépare la mise à la corbeille et la montre : rien ne bouge.
#[tauri::command(async)]
pub fn apercu_du_menage(etat: State<'_, Etat>, analyse: u32, choisis: Vec<Choisi>) -> Result<Apercu, String> {
    let zones = Zones::du_pc(etat.dossier.racine())?;
    let (apercu, prets) = preparer(&*consulter(analyse)?, &zones, choisis)?;
    garder(Preparation {
        numero: apercu.numero,
        analyse,
        prets,
    });
    Ok(apercu)
}

/// Met à la corbeille ce que cet aperçu a montré, et corrige l'analyse. « Annuler » s'arrête entre deux lots : ce qui
/// est déjà dans la corbeille y reste.
#[tauri::command(async)]
pub fn mettre_a_la_corbeille(
    app: AppHandle,
    etat: State<'_, Etat>,
    apercu: u32,
) -> Result<BilanDuMenage, String> {
    let _seule = reserver()?;
    let zones = Zones::du_pc(etat.dossier.racine())?;
    let preparation = reprendre(apercu)?;
    let analyse = consulter(preparation.analyse)?;
    let tache = taches::commencer(&app, TACHE);
    tache.en_grand();
    // Relire la copie qui reste peut durer : cela s'annule toujours.
    if preparation.prets.len() <= LOT_MIN && preparation.prets.iter().all(|p| p.double.is_none()) {
        tache.sans_annulation();
    }
    let mut dit = None;
    let bilan = envoyer(
        &analyse,
        &zones,
        &preparation.prets,
        |chemins| corbeille::envoyer(&etat.dossier, chemins),
        |a| {
            if dit.is_none_or(|(faits, quand): (usize, Instant)| faits != a.faits || quand.elapsed() >= PAS) {
                dit = Some((a.faits, Instant::now()));
                #[allow(clippy::cast_precision_loss)]
                let part = (a.faits > 0).then(|| a.faits as f64 / a.total as f64);
                tache.avancer(part, &a.to_string());
            }
            tache.annulee()
        },
    );
    let resume = resumer(&bilan);
    tache.finir(if bilan.annule { Err(resume) } else { Ok(resume) });
    Ok(bilan)
}

/// Où en est l'envoi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Avancee {
    faits: usize,
    total: usize,
    /// Les octets relus dans les copies qui restent.
    relus: u64,
}

impl std::fmt::Display for Avancee {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (faits, total) = (milliers(en_u64(self.faits)), milliers(en_u64(self.total)));
        write!(f, "{faits} sur {total}")?;
        if self.relus > 0 {
            write!(f, ", {} relus dans les copies qui restent", taille(self.relus))?;
        }
        Ok(())
    }
}

pub(crate) fn en_u64(nombre: usize) -> u64 {
    u64::try_from(nombre).unwrap_or(u64::MAX)
}

fn resumer(bilan: &BilanDuMenage) -> String {
    let gardes = bilan.partis.iter().filter(|p| !p.perdu).count();
    let mut resume = format!(
        "{} dans la corbeille, {}",
        milliers(en_u64(gardes)),
        taille(bilan.taille)
    );
    if bilan.nombre_restes > 0 {
        resume = format!(
            "{resume} ; {} à leur place",
            milliers(en_u64(bilan.nombre_restes))
        );
    }
    resume
}

fn garder(preparation: Preparation) {
    *PREPARATION.lock().unwrap_or_else(PoisonError::into_inner) = Some(preparation);
}

/// L'aperçu que la personne vient d'accepter.
fn reprendre(numero: u32) -> Result<Preparation, String> {
    let mut derniere = PREPARATION.lock().unwrap_or_else(PoisonError::into_inner);
    derniere
        .take_if(|p| p.numero == numero)
        .ok_or_else(|| "Cet aperçu n'est plus à jour : rouvre-le.".to_owned())
}

/// Retrouve chaque élément choisi, écarte ce qui est protégé ou déjà compris dans un dossier choisi, et rend ce qui
/// partira après l'accord.
fn preparer(analyse: &Analyse, zones: &Zones, choisis: Vec<Choisi>) -> Result<(Apercu, Vec<Pret>), String> {
    if choisis.is_empty() {
        return Err("Choisis d'abord ce qui doit partir.".to_owned());
    }
    if choisis.len() > CHOISIS_MAX {
        return Err(format!(
            "C'est trop à la fois : {} éléments au plus.",
            milliers(en_u64(CHOISIS_MAX))
        ));
    }
    let mut tri = Tri::default();
    let (mut dossiers, mut fichiers) = (Vec::new(), HashMap::<Id, HashSet<String>>::new());
    for choisi in choisis.into_iter().collect::<HashSet<_>>() {
        match choisi {
            Choisi::Dossier { id } => dossiers.push(id),
            Choisi::Fichier { id, nom } => {
                fichiers.entry(id).or_default().insert(nom);
            }
        }
    }
    // Un dossier porte un numéro plus petit que ce qu'il contient : celui du dessus passe le premier.
    dossiers.sort_unstable();
    for id in dossiers {
        tri.dossier(analyse, zones, id)?;
    }
    for (id, noms) in fichiers {
        tri.fichiers(analyse, zones, id, noms)?;
    }
    tri.garder_une_copie(analyse);
    let Tri {
        mut prets,
        ecartes,
        compris,
        ..
    } = tri;
    prets.sort_by(|a, b| (b.taille, &a.chemin).cmp(&(a.taille, &b.chemin)));
    let somme = |valeur: fn(&Pret) -> u64| prets.iter().map(valeur).fold(0, u64::saturating_add);
    let dossiers = prets.iter().filter(|p| p.fichier.is_none()).count();
    let illisible = {
        let arbre = analyse.arbre();
        prets
            .iter()
            .any(|p| p.fichier.is_none() && arbre.ligne(p.dossier).is_some_and(|l| l.illisibles > 0))
    };
    let apercu = Apercu {
        numero: NUMERO.fetch_add(1, Ordering::SeqCst) + 1,
        elements: prets
            .iter()
            .take(MONTRES_MAX)
            .map(|p| ElementMontre {
                genre: p.genre(),
                chemin: String::from_utf16_lossy(&p.chemin),
                taille: p.taille,
                place: p.place,
            })
            .collect(),
        nombre: prets.len(),
        dossiers,
        fichiers: somme(|p| p.fichiers),
        taille: somme(|p| p.taille),
        place: somme(|p| p.place),
        compris,
        nombre_ecartes: ecartes.len(),
        ecartes: premiers(ecartes),
        incomplet: dossiers > 0 && (analyse.partielle() || illisible),
        doublons: prets.iter().filter(|p| p.double.is_some()).count(),
    };
    Ok((apercu, prets))
}

fn premiers(mut restes: Vec<Reste>) -> Vec<Reste> {
    restes.sort_by(|a, b| a.chemin.cmp(&b.chemin));
    restes.truncate(MONTRES_MAX);
    restes
}

/// Le tri de ce qui est choisi.
#[derive(Default)]
struct Tri {
    prets: Vec<Pret>,
    ecartes: Vec<Reste>,
    compris: usize,
    /// Les dossiers qui partent.
    dossiers: HashSet<Id>,
}

impl Tri {
    /// Un dossier qui part contient-il celui-ci, ou est-ce lui ?
    fn deja_pris(&self, analyse: &Analyse, id: Id) -> bool {
        let arbre = analyse.arbre();
        let mut courant = Some(id);
        while let Some(c) = courant {
            if self.dossiers.contains(&c) {
                return true;
            }
            courant = arbre.parent(c);
        }
        false
    }

    /// La dernière copie d'un doublon connu ne part pas.
    fn garder_une_copie(&mut self, analyse: &Analyse) {
        let prets = std::mem::take(&mut self.prets);
        let tri = doublons::garder_une_copie(analyse, prets, |id| self.deja_pris(analyse, id));
        self.prets = tri.prets;
        for (chemin, raison) in tri.gardes {
            self.ecarter(&chemin, raison);
        }
    }

    fn ecarter(&mut self, chemin: &[u16], raison: impl Into<String>) {
        self.ecartes.push(Reste {
            chemin: String::from_utf16_lossy(chemin),
            raison: raison.into(),
        });
    }

    fn dossier(&mut self, analyse: &Analyse, zones: &Zones, id: Id) -> Result<(), String> {
        let chemin = analyse.chemin(id)?;
        if self.deja_pris(analyse, id) {
            self.compris += 1;
            return Ok(());
        }
        let Some(ligne) = analyse.arbre().ligne(id) else {
            return Ok(());
        };
        let pret = Pret {
            dossier: id,
            fichier: None,
            chemin,
            taille: ligne.taille,
            place: ligne.place,
            modifie: ligne.modifie,
            fichiers: ligne.fichiers.into(),
            double: None,
        };
        match verifier(analyse, zones, &pret) {
            Ok(_) => {
                self.dossiers.insert(id);
                self.prets.push(pret);
            }
            Err(raison) => self.ecarter(&pret.chemin, raison),
        }
        Ok(())
    }

    /// Les fichiers choisis dans un même dossier, qui ne se relit qu'une fois.
    fn fichiers(
        &mut self,
        analyse: &Analyse,
        zones: &Zones,
        id: Id,
        noms: HashSet<String>,
    ) -> Result<(), String> {
        let dossier = analyse.chemin(id)?;
        if self.deja_pris(analyse, id) {
            self.compris += noms.len();
            return Ok(());
        }
        let mut trouves: HashMap<String, Vec<Pret>> = HashMap::new();
        let lu = lire_les_fichiers(&dossier, &mut |e| {
            let nom = String::from_utf16_lossy(e.nom);
            if noms.contains(&nom) && analyse.filtre().garde_le_fichier(&e) {
                trouves.entry(nom).or_default().push(Pret {
                    dossier: id,
                    fichier: Some(e.nom.to_vec()),
                    chemin: dans(&dossier, e.nom),
                    taille: e.taille,
                    place: e.place,
                    modifie: e.modifie,
                    fichiers: 1,
                    double: None,
                });
            }
        });
        for nom in noms {
            let affiche = dans(&dossier, &nom.encode_utf16().collect::<Vec<_>>());
            if let Err(raison) = &lu {
                self.ecarter(&affiche, raison.clone());
                continue;
            }
            match trouves.remove(&nom).as_deref() {
                Some([pret]) => match verifier(analyse, zones, pret) {
                    Ok(_) => self.prets.push(pret.clone()),
                    Err(raison) => self.ecarter(&affiche, raison),
                },
                None | Some([]) => self.ecarter(&affiche, PLUS_LA),
                Some(_) => self.ecarter(&affiche, "deux fichiers s'écrivent ainsi à l'écran"),
            }
        }
        Ok(())
    }
}

/// Le chemin d'un élément posé dans ce dossier.
pub(crate) fn dans(dossier: &[u16], nom: &[u16]) -> Vec<u16> {
    let separateur = u16::from(b'\\');
    let mut chemin = dossier.to_vec();
    if chemin.last() != Some(&separateur) {
        chemin.push(separateur);
    }
    chemin.extend_from_slice(nom);
    chemin
}

const PLUS_LA: &str = "il n'est plus là";
const CHANGE: &str = "il a changé depuis l'analyse : relance-la";
const LIEN: &str = "son dossier est devenu un lien vers un autre endroit";

pub(crate) fn chemin_de(utf16: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(utf16))
}

/// L'élément est-il toujours celui de l'analyse, et hors des zones protégées ? Rend son chemin.
fn verifier(analyse: &Analyse, zones: &Zones, pret: &Pret) -> Result<PathBuf, String> {
    if pret.fichier.is_none() && pret.dossier == RACINE {
        return Err("c'est le dossier analysé : analyse celui du dessus pour le choisir".to_owned());
    }
    let chemin = chemin_de(&pret.chemin);
    let (Some(dossier), Some(nom)) = (chemin.parent(), chemin.file_name()) else {
        return Err("c'est un disque entier".to_owned());
    };
    let infos = fs::symlink_metadata(&chemin).map_err(|e| illisible(&e))?;
    // Un fichier qui a changé de taille n'est plus celui que l'aperçu a montré.
    let change = pret.fichier.as_ref().is_some_and(|_| infos.len() != pret.taille);
    if infos.is_symlink() || infos.is_dir() != pret.fichier.is_none() || change {
        return Err(CHANGE.to_owned());
    }
    // Un dossier de l'analyse remplacé par un lien mènerait à un contenu que la personne n'a pas vu.
    let racine = analyse.arbre().chemin(RACINE).map(|r| chemin_de(&r));
    let au_dessus = dossier
        .ancestors()
        .take_while(|a| racine.as_deref() != Some(*a) && a.parent().is_some());
    for ancetre in au_dessus {
        if fs::symlink_metadata(ancetre)
            .map_err(|e| illisible(&e))?
            .is_symlink()
        {
            return Err(LIEN.to_owned());
        }
    }
    let reel = fs::canonicalize(dossier).map_err(|e| illisible(&e))?.join(nom);
    match zones.raison(&reel) {
        Some(raison) => Err(raison.to_owned()),
        None => Ok(chemin),
    }
}

fn illisible(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => PLUS_LA.to_owned(),
        ErrorKind::PermissionDenied => "Windows en refuse l'accès".to_owned(),
        _ => format!("il ne se lit pas : {e}"),
    }
}

/// Envoie les éléments lot par lot et corrige l'analyse après chacun. `suivre` reçoit où on en est, et dit s'il faut
/// s'arrêter.
fn envoyer(
    analyse: &Analyse,
    zones: &Zones,
    prets: &[Pret],
    mut deposer: impl FnMut(&[PathBuf]) -> Vec<Envoi>,
    mut suivre: impl FnMut(Avancee) -> bool,
) -> BilanDuMenage {
    let (mut partis, mut restes, mut annule) = (Vec::new(), Vec::new(), false);
    let (mut taille, mut place) = (0_u64, 0_u64);
    let pas = prets.len().div_ceil(LOTS).max(LOT_MIN);
    // Les copies qui restent, relues et tenues ouvertes jusqu'au départ des autres.
    let mut gardes: HashMap<usize, Option<Garde>> = HashMap::new();
    let mut avancee = Avancee {
        faits: 0,
        total: prets.len(),
        relus: 0,
    };
    for (rang, lot) in prets.chunks(pas).enumerate() {
        avancee.faits = rang * pas;
        if suivre(avancee) {
            annule = true;
            break;
        }
        gardes.retain(|numero, _| {
            lot.iter()
                .any(|p| p.double.as_ref().is_some_and(|d| d.numero == *numero))
        });
        let mut chemins = Vec::with_capacity(lot.len());
        let mut envoyes = Vec::with_capacity(lot.len());
        for pret in lot {
            let verifie = verifier(analyse, zones, pret).and_then(|chemin| {
                let Some(double) = &pret.double else {
                    return Ok(chemin);
                };
                double.inchange(&pret.chemin)?;
                let garde = gardes.entry(double.numero).or_insert_with(|| {
                    match double.tenir(&mut |n| {
                        avancee.relus = avancee.relus.saturating_add(n);
                        suivre(avancee)
                    }) {
                        Tenue::Oui(garde) => Some(garde),
                        Tenue::Non => None,
                        Tenue::Annulee => {
                            annule = true;
                            None
                        }
                    }
                });
                garde
                    .as_ref()
                    .map(|_| chemin)
                    .ok_or_else(|| doublons::SEULE.to_owned())
            });
            if annule {
                break;
            }
            match verifie {
                Ok(chemin) => {
                    // Lu avant son départ : après, l'analyse ne saurait plus quels types retirer.
                    envoyes.push((pret, relever(analyse, pret)));
                    chemins.push(chemin);
                }
                Err(raison) => restes.push(reste(pret, raison)),
            }
        }
        // Annulé pendant une relecture : rien de ce lot n'est parti.
        if annule {
            break;
        }
        if chemins.is_empty() {
            continue;
        }
        let mut sortis = Vec::with_capacity(envoyes.len());
        for ((pret, releve), envoi) in envoyes.into_iter().zip(deposer(&chemins)) {
            let perdu = match envoi.issue {
                Issue::EnCorbeille => false,
                Issue::Perdu => true,
                Issue::Refuse(raison) => {
                    restes.push(reste(pret, raison));
                    continue;
                }
            };
            if !perdu {
                taille = taille.saturating_add(pret.taille);
                place = place.saturating_add(pret.place);
            }
            partis.push(Parti {
                genre: pret.genre(),
                dossier: pret.dossier,
                nom: pret
                    .fichier
                    .as_deref()
                    .map(String::from_utf16_lossy)
                    .unwrap_or_default(),
                chemin: String::from_utf16_lossy(&pret.chemin),
                perdu,
            });
            sortis.push((pret, releve));
        }
        retirer(analyse, &sortis);
    }
    BilanDuMenage {
        partis,
        taille,
        place,
        nombre_restes: restes.len(),
        restes: premiers(restes),
        annule,
        racine: analyse
            .arbre()
            .ligne(RACINE)
            .unwrap_or_else(|| Ligne::vide(RACINE, GenreDeLigne::Dossier)),
    }
}

fn reste(pret: &Pret, raison: String) -> Reste {
    Reste {
        chemin: String::from_utf16_lossy(&pret.chemin),
        raison,
    }
}

/// Les types, l'âge et les plus gros fichiers de ce qui va partir, comptés comme l'analyse les a comptés.
fn relever(analyse: &Analyse, pret: &Pret) -> Releve {
    let date = analyse.releve().date();
    if let Some(nom) = &pret.fichier {
        let mut releve = Releve::nouveau(date);
        releve.compter(
            pret.dossier,
            &Element {
                nom,
                genre: Genre::Fichier,
                taille: pret.taille,
                place: pret.place,
                modifie: pret.modifie,
                en_ligne: false,
            },
        );
        return releve;
    }
    analyser_au(
        Cible::Dossier(&pret.chemin),
        analyse.filtre(),
        date,
        &Compteurs::default(),
        &AtomicBool::new(false),
    )
    .1
}

/// Corrige l'analyse de ce qui est parti.
fn retirer(analyse: &Analyse, sortis: &[(&Pret, Releve)]) {
    // Relus avant de prendre les verrous : la page continue de lire pendant ce temps.
    let touches: HashSet<Id> = sortis
        .iter()
        .filter(|(p, _)| p.fichier.is_some())
        .map(|(p, _)| p.dossier)
        .collect();
    let relus: Vec<_> = touches
        .into_iter()
        .filter_map(|id| Some((id, relire(&analyse.chemin(id).ok()?, analyse.filtre()))))
        .collect();
    let mut arbre = analyse.arbre_mut();
    let mut releve = analyse.releve_mut();
    for (pret, parti) in sortis {
        releve.retirer(parti, |g| match &pret.fichier {
            Some(nom) => g.dossier == pret.dossier && *g.nom == **nom,
            None => arbre.est_dans(g.dossier, pret.dossier),
        });
    }
    for (pret, _) in sortis.iter().filter(|(p, _)| p.fichier.is_none()) {
        arbre.retirer(pret.dossier);
    }
    for (id, directs) in relus {
        arbre.relire(id, directs);
    }
    drop((arbre, releve));
    analyse.oublier_la_branche();
    let fichiers: HashSet<(Id, &[u16])> = sortis
        .iter()
        .filter_map(|(p, _)| Some((p.dossier, p.fichier.as_deref()?)))
        .collect();
    doublons::oublier(analyse, |dossier, nom| fichiers.contains(&(dossier, nom)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use aria_disque::arbre::Mesure;
    use aria_disque::filtre::Filtres;
    use std::path::Path;

    /// Un dossier analysé, et à côté un dossier qui tient lieu de corbeille et un de données d'une appli.
    struct Essai {
        _temp: tempfile::TempDir,
        dossier: PathBuf,
        corbeille: PathBuf,
        donnees: PathBuf,
    }

    impl Essai {
        /// « garder.txt » (5 octets), « gros » (3 000, dont 1 000 dans « gros\\dedans ») et « petit\\a.iso » (10).
        fn nouveau() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let base = fs::canonicalize(temp.path()).unwrap();
            let sous = |nom: &str| base.join(nom);
            let essai = Self {
                dossier: sous("analyse"),
                corbeille: sous("corbeille"),
                donnees: sous("donnees"),
                _temp: temp,
            };
            for dossier in [&essai.corbeille, &essai.donnees] {
                fs::create_dir(dossier).unwrap();
            }
            essai.ecrire("garder.txt", 5);
            essai.ecrire(r"gros\film.mkv", 2000);
            essai.ecrire(r"gros\dedans\b.zip", 1000);
            essai.ecrire(r"petit\a.iso", 10);
            essai
        }

        fn ecrire(&self, nom: &str, octets: usize) {
            let chemin = self.dossier.join(nom);
            fs::create_dir_all(chemin.parent().unwrap()).unwrap();
            fs::write(chemin, vec![0_u8; octets]).unwrap();
        }

        fn analyse(&self) -> Analyse {
            Analyse::d_essai(&self.dossier, Filtres::default())
        }

        fn zones(&self) -> Zones {
            Zones::du_pc(&self.donnees).unwrap()
        }

        /// Une corbeille d'essai : le dossier d'à côté. Elle refuse « refuser » et perd « perdre ».
        fn deposer(&self) -> impl FnMut(&[PathBuf]) -> Vec<Envoi> + '_ {
            |chemins| {
                let geste = |chemin: &PathBuf| {
                    let nom = chemin.file_name().unwrap();
                    let issue = if nom == "refuser" {
                        Issue::Refuse("il est ouvert dans un autre programme".to_owned())
                    } else {
                        fs::rename(chemin, self.corbeille.join(nom)).unwrap();
                        if nom == "perdre" {
                            Issue::Perdu
                        } else {
                            Issue::EnCorbeille
                        }
                    };
                    Envoi {
                        chemin: chemin.display().to_string(),
                        issue,
                    }
                };
                chemins.iter().map(geste).collect()
            }
        }
    }

    fn jonction(lien: &Path, cible: &Path) {
        let systeme = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let lisible = |c: &Path| c.display().to_string().replace(r"\\?\", "");
        let fait = std::process::Command::new(systeme.join(r"System32\cmd.exe"))
            .args(["/d", "/c", "mklink", "/J"])
            .args([lisible(lien), lisible(cible)])
            .output()
            .unwrap();
        assert!(fait.status.success(), "{fait:?}");
    }

    /// Le numéro d'un dossier de l'analyse, par son chemin sous la racine.
    fn id(analyse: &Analyse, nom: &str) -> Id {
        let arbre = analyse.arbre();
        nom.split('\\').fold(RACINE, |parent, morceau| {
            let tri = serde_json::from_str(r#"{"colonne":"nom","inverse":false}"#).unwrap();
            let lignes = arbre.contenu(parent, Mesure::Taille, tri, 1000, None).unwrap();
            lignes.iter().find(|l| l.nom == morceau).unwrap().id
        })
    }

    fn fichier(id: Id, nom: &str) -> Choisi {
        Choisi::Fichier {
            id,
            nom: nom.to_owned(),
        }
    }

    fn noms(restes: &[Reste]) -> Vec<(&str, &str)> {
        let nom = |r: &'_ Reste| r.chemin.rfind('\\').map_or(0, |i| i + 1);
        restes
            .iter()
            .map(|r| (&r.chemin[nom(r)..], r.raison.as_str()))
            .collect()
    }

    #[test]
    fn la_page_ne_choisit_que_par_numero() {
        let lu = |texte: &str| serde_json::from_str::<Choisi>(texte);
        assert_eq!(
            lu(r#"{"genre":"dossier","id":3}"#).unwrap(),
            Choisi::Dossier { id: 3 }
        );
        assert_eq!(
            lu(r#"{"genre":"fichier","id":3,"nom":"a"}"#).unwrap(),
            fichier(3, "a")
        );
        assert!(lu(r#"{"genre":"fichiers","id":3}"#).is_err());
        assert!(lu(r#"{"genre":"dossier","chemin":"C:\\\\Windows"}"#).is_err());
    }

    #[test]
    fn l_apercu_ne_compte_rien_deux_fois_et_ne_touche_a_rien() {
        let essai = Essai::nouveau();
        let analyse = essai.analyse();
        let (gros, dedans) = (id(&analyse, "gros"), id(&analyse, r"gros\dedans"));
        let (apercu, prets) = preparer(
            &analyse,
            &essai.zones(),
            vec![
                fichier(RACINE, "garder.txt"),
                Choisi::Dossier { id: dedans },
                Choisi::Dossier { id: gros },
                Choisi::Dossier { id: gros },
                fichier(gros, "film.mkv"),
            ],
        )
        .unwrap();
        assert_eq!((apercu.nombre, apercu.dossiers, apercu.fichiers), (2, 1, 3));
        assert_eq!((apercu.taille, apercu.compris), (3005, 2));
        assert!(apercu.elements[0].chemin.ends_with(r"\gros"));
        assert_eq!(prets.len(), 2);
        assert!(!apercu.incomplet && apercu.ecartes.is_empty());
        assert!(essai.dossier.join("gros").exists() && essai.dossier.join("garder.txt").exists());
    }

    #[test]
    fn ce_que_la_page_invente_ne_part_pas() {
        let essai = Essai::nouveau();
        essai.ecrire("cache.tmp", 1);
        let filtres = Filtres {
            exclure: vec!["*.tmp".to_owned()],
            ..Filtres::default()
        };
        let analyse = Analyse::d_essai(&essai.dossier, filtres);
        let zones = essai.zones();
        let voulu = |choisi| preparer(&analyse, &zones, vec![choisi]).map(|(a, _)| (a.nombre, a.ecartes));
        // Un nom qui n'est pas celui d'un fichier de ce dossier, ou que l'analyse ne montre pas.
        for nom in [
            "absent.txt",
            r"petit\a.iso",
            r"..\donnees",
            "gros",
            "..",
            "",
            "garder.txt ",
            "garder.txt:flux",
            "cache.tmp",
        ] {
            let (nombre, ecartes) = voulu(fichier(RACINE, nom)).unwrap();
            assert_eq!(
                (nombre, ecartes.len(), ecartes[0].raison.as_str()),
                (0, 1, PLUS_LA),
                "{nom}"
            );
        }
        let (nombre, ecartes) = voulu(Choisi::Dossier { id: RACINE }).unwrap();
        assert!(nombre == 0 && ecartes[0].raison.contains("dossier analysé"));
        assert!(voulu(Choisi::Dossier { id: 999 }).is_err());
        assert!(voulu(fichier(999, "garder.txt")).is_err());
        assert!(preparer(&analyse, &zones, Vec::new()).is_err());
        let trop = (0..=10_000).map(|i| fichier(RACINE, &i.to_string())).collect();
        assert!(preparer(&analyse, &zones, trop).is_err());
        // Filtrée, l'analyse prévient qu'un dossier part entier.
        let petit = Choisi::Dossier {
            id: id(&analyse, "petit"),
        };
        assert!(preparer(&analyse, &zones, vec![petit]).unwrap().0.incomplet);
    }

    #[test]
    fn un_dossier_protege_reste_mais_pas_ce_qui_l_entoure() {
        let essai = Essai::nouveau();
        let analyse = essai.analyse();
        // Les données d'une appli Aria sont dans « gros\\dedans ».
        let zones = Zones::du_pc(&essai.dossier.join(r"gros\dedans")).unwrap();
        let (gros, dedans) = (id(&analyse, "gros"), id(&analyse, r"gros\dedans"));
        let choisis = vec![
            Choisi::Dossier { id: gros },
            Choisi::Dossier { id: dedans },
            fichier(dedans, "b.zip"),
            fichier(gros, "film.mkv"),
        ];
        let (apercu, prets) = preparer(&analyse, &zones, choisis).unwrap();
        assert_eq!(apercu.nombre_ecartes, 3);
        assert_eq!((prets.len(), apercu.compris), (1, 0));
        assert!(apercu.elements[0].chemin.ends_with(r"\film.mkv"));
        // La zone se vérifie aussi au moment d'agir.
        let bilan = envoyer(
            &analyse,
            &zones,
            &toutes(&analyse, &essai),
            |_| panic!("rien ne part"),
            |_| false,
        );
        assert_eq!(bilan.nombre_restes, 1);
    }

    /// « gros », prêt à partir comme si rien n'était protégé.
    fn toutes(analyse: &Analyse, essai: &Essai) -> Vec<Pret> {
        let gros = Choisi::Dossier {
            id: id(analyse, "gros"),
        };
        preparer(analyse, &essai.zones(), vec![gros]).unwrap().1
    }

    #[test]
    fn ce_qui_part_ne_compte_plus_dans_l_analyse() {
        let essai = Essai::nouveau();
        essai.ecrire("refuser", 7);
        essai.ecrire("perdre", 8);
        let analyse = essai.analyse();
        let zones = essai.zones();
        let petit = id(&analyse, "petit");
        let choisis = vec![
            Choisi::Dossier {
                id: id(&analyse, "gros"),
            },
            fichier(petit, "a.iso"),
            fichier(RACINE, "refuser"),
            fichier(RACINE, "perdre"),
        ];
        let (_, prets) = preparer(&analyse, &zones, choisis).unwrap();
        let bilan = envoyer(&analyse, &zones, &prets, essai.deposer(), |_| false);
        assert_eq!((bilan.taille, bilan.partis.len(), bilan.annule), (3010, 3, false));
        let perdus: Vec<_> = bilan
            .partis
            .iter()
            .filter(|p| p.perdu)
            .map(|p| p.nom.as_str())
            .collect();
        assert_eq!(perdus, ["perdre"]);
        assert_eq!(
            noms(&bilan.restes),
            [("refuser", "il est ouvert dans un autre programme")]
        );
        // L'analyse corrigée dit la même chose qu'une analyse refaite.
        let refaite = essai.analyse();
        let racine = |a: &Analyse| {
            let l = a.arbre().ligne(RACINE).unwrap();
            (l.taille, l.place, l.fichiers, l.dossiers)
        };
        assert_eq!(racine(&analyse), racine(&refaite));
        assert_eq!((bilan.racine.taille, bilan.racine.fichiers), (12, 2));
        assert_eq!(
            analyse.releve().familles(Mesure::Taille),
            refaite.releve().familles(Mesure::Taille)
        );
        let mut gros: Vec<_> = analyse.releve().gros().map(|g| g.taille).collect();
        gros.sort_unstable();
        assert_eq!(gros, [5, 7]);
        assert_eq!(analyse.arbre().ligne(petit).unwrap().fichiers, 0);
    }

    #[test]
    fn ce_qui_a_change_depuis_l_apercu_reste() {
        let essai = Essai::nouveau();
        let ailleurs = essai.donnees.join("precieux");
        fs::create_dir(&ailleurs).unwrap();
        fs::write(ailleurs.join("b.zip"), vec![0_u8; 1000]).unwrap();
        let analyse = essai.analyse();
        let zones = Zones::du_pc(&essai.corbeille).unwrap();
        let (gros, dedans, petit) = (
            id(&analyse, "gros"),
            id(&analyse, r"gros\dedans"),
            id(&analyse, "petit"),
        );
        let choisis = vec![
            fichier(RACINE, "garder.txt"),
            fichier(gros, "film.mkv"),
            fichier(dedans, "b.zip"),
            Choisi::Dossier { id: petit },
        ];
        let (_, prets) = preparer(&analyse, &zones, choisis).unwrap();
        assert_eq!(prets.len(), 4);
        // Un fichier réécrit, un fichier disparu, un dossier et le dossier d'un fichier remplacés par des liens.
        essai.ecrire("garder.txt", 6);
        fs::remove_file(essai.dossier.join(r"gros\film.mkv")).unwrap();
        for nom in [r"gros\dedans", "petit"] {
            fs::remove_dir_all(essai.dossier.join(nom)).unwrap();
            jonction(&essai.dossier.join(nom), &ailleurs);
        }
        let bilan = envoyer(&analyse, &zones, &prets, |_| panic!("rien ne part"), |_| false);
        assert!(bilan.partis.is_empty());
        assert_eq!(
            noms(&bilan.restes),
            [
                ("garder.txt", CHANGE),
                ("b.zip", LIEN),
                ("film.mkv", PLUS_LA),
                ("petit", CHANGE)
            ]
        );
        assert!(ailleurs.join("b.zip").exists());
        for nom in [r"gros\dedans", "petit"] {
            fs::remove_dir(essai.dossier.join(nom)).unwrap();
        }
    }

    #[test]
    fn annuler_s_arrete_entre_deux_lots() {
        let essai = Essai::nouveau();
        for i in 0..25 {
            essai.ecrire(&format!(r"lot\{i:02}"), 1);
        }
        let analyse = essai.analyse();
        let zones = essai.zones();
        let lot = id(&analyse, "lot");
        let choisis = (0..25).map(|i| fichier(lot, &format!("{i:02}"))).collect();
        let (_, prets) = preparer(&analyse, &zones, choisis).unwrap();
        let mut vus = Vec::new();
        let bilan = envoyer(&analyse, &zones, &prets, essai.deposer(), |a| {
            vus.push((a.faits, a.total));
            a.faits >= 20
        });
        assert_eq!(vus, [(0, 25), (10, 25), (20, 25)]);
        assert!(bilan.annule);
        assert_eq!((bilan.partis.len(), bilan.nombre_restes), (20, 0));
        assert_eq!(analyse.arbre().ligne(lot).unwrap().fichiers, 5);
    }

    /// Cherche les doublons de l'analyse, comme la page le demande.
    fn doubler(analyse: &Analyse) {
        let demande = aria_disque::doublons::Demande {
            dossier: RACINE,
            taille_min: 1,
            filtre: analyse.filtre(),
            proteger: &|_, noms| vec![None; noms.len()],
        };
        let trouves = aria_disque::doublons::chercher_les_doublons(
            &analyse.arbre(),
            &demande,
            &aria_disque::doublons::Suivi::default(),
            &AtomicBool::new(false),
        );
        *analyse.doublons() = Some(trouves);
    }

    /// « double\\a », « double\\b » et « autre\\c », identiques ; « a » est le plus ancien.
    fn trois_copies() -> (Essai, Analyse) {
        let essai = Essai::nouveau();
        for (nom, jours) in [(r"double\a", 3), (r"double\b", 2), (r"autre\c", 1)] {
            essai.ecrire(nom, 40_000);
            vieillir(&essai.dossier.join(nom), jours);
        }
        let analyse = essai.analyse();
        doubler(&analyse);
        assert_eq!(copies(&analyse), [3]);
        (essai, analyse)
    }

    fn vieillir(chemin: &Path, jours: u64) {
        let date = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - jours * 86_400);
        let fichier = fs::File::options().write(true).open(chemin).unwrap();
        fichier.set_modified(date).unwrap();
    }

    /// Combien de copies compte chaque groupe.
    fn copies(analyse: &Analyse) -> Vec<usize> {
        let doublons = analyse.doublons();
        doublons
            .as_ref()
            .unwrap()
            .groupes
            .iter()
            .map(|g| g.copies.len())
            .collect()
    }

    /// Les trois copies, cochées.
    fn les_trois(analyse: &Analyse) -> Vec<Choisi> {
        let (double, autre) = (id(analyse, "double"), id(analyse, "autre"));
        vec![fichier(double, "a"), fichier(double, "b"), fichier(autre, "c")]
    }

    #[test]
    fn la_derniere_copie_d_un_doublon_reste() {
        let (essai, analyse) = trois_copies();
        let zones = essai.zones();
        let (apercu, prets) = preparer(&analyse, &zones, les_trois(&analyse)).unwrap();
        assert_eq!((apercu.nombre, apercu.doublons), (2, 2));
        assert_eq!(noms(&apercu.ecartes), [("a", doublons::DERNIERE)]);
        let garde = essai.dossier.join(r"double\a");
        let mut deposer = essai.deposer();
        let mut relus = 0;
        let bilan = envoyer(
            &analyse,
            &zones,
            &prets,
            |chemins| {
                // Tant que les autres partent, la copie gardée ne se change ni ne se supprime.
                assert!(fs::remove_file(&garde).is_err() && fs::write(&garde, b"x").is_err());
                deposer(chemins)
            },
            |a| {
                relus = a.relus;
                false
            },
        );
        assert_eq!((bilan.partis.len(), bilan.nombre_restes, relus), (2, 0, 40_000));
        assert_eq!(fs::read(&garde).unwrap().len(), 40_000);
        // Seul désormais, ce fichier n'est plus un doublon : c'est un fichier comme un autre.
        assert!(copies(&analyse).is_empty());
        let seul = vec![fichier(id(&analyse, "double"), "a")];
        assert_eq!(preparer(&analyse, &zones, seul).unwrap().0.nombre, 1);
    }

    #[test]
    fn un_dossier_qui_part_n_emporte_pas_l_unique_copie_d_un_fichier_coche() {
        let (essai, analyse) = trois_copies();
        let zones = essai.zones();
        let (double, autre) = (id(&analyse, "double"), id(&analyse, "autre"));
        let choisis = vec![Choisi::Dossier { id: double }, fichier(autre, "c")];
        let (apercu, _) = preparer(&analyse, &zones, choisis).unwrap();
        assert_eq!((apercu.nombre, apercu.dossiers, apercu.doublons), (1, 1, 0));
        assert_eq!(noms(&apercu.ecartes), [("c", doublons::DERNIERE)]);
        // Le dossier seul part : « c » reste, et n'a plus de double.
        let (_, prets) = preparer(&analyse, &zones, vec![Choisi::Dossier { id: double }]).unwrap();
        let bilan = envoyer(&analyse, &zones, &prets, essai.deposer(), |_| false);
        assert_eq!((bilan.partis.len(), copies(&analyse).len()), (1, 0));
    }

    #[test]
    fn sans_copie_relue_rien_ne_part() {
        // La copie gardée, réécrite à la même taille et à la même date, ou supprimée.
        for supprimer in [false, true] {
            let (essai, analyse) = trois_copies();
            let zones = essai.zones();
            let (_, prets) = preparer(&analyse, &zones, les_trois(&analyse)).unwrap();
            let garde = essai.dossier.join(r"double\a");
            if supprimer {
                fs::remove_file(&garde).unwrap();
            } else {
                fs::write(&garde, vec![1_u8; 40_000]).unwrap();
                vieillir(&garde, 3);
            }
            let bilan = envoyer(&analyse, &zones, &prets, |_| panic!("rien ne part"), |_| false);
            assert_eq!(
                noms(&bilan.restes),
                [("c", doublons::SEULE), ("b", doublons::SEULE)],
                "supprimée : {supprimer}"
            );
        }
    }

    #[test]
    fn une_copie_changee_depuis_la_recherche_reste() {
        let (essai, analyse) = trois_copies();
        let zones = essai.zones();
        let (_, prets) = preparer(&analyse, &zones, les_trois(&analyse)).unwrap();
        // Même taille : seule sa date dit qu'il a été réécrit.
        fs::write(essai.dossier.join(r"double\b"), vec![1_u8; 40_000]).unwrap();
        let bilan = envoyer(&analyse, &zones, &prets, essai.deposer(), |_| false);
        assert_eq!(bilan.partis.len(), 1);
        assert_eq!(noms(&bilan.restes), [("b", doublons::CHANGEE)]);
        // À l'aperçu aussi, et la seule qui n'a pas changé reste avec elles.
        let (essai, analyse) = trois_copies();
        for nom in [r"double\b", r"autre\c"] {
            fs::write(essai.dossier.join(nom), vec![1_u8; 40_000]).unwrap();
        }
        let (apercu, prets) = preparer(&analyse, &essai.zones(), les_trois(&analyse)).unwrap();
        assert!(prets.is_empty());
        assert_eq!(
            noms(&apercu.ecartes),
            [
                ("c", doublons::CHANGEE),
                ("a", doublons::DERNIERE),
                ("b", doublons::CHANGEE)
            ]
        );
    }

    #[test]
    fn annuler_pendant_la_relecture_ne_deplace_rien() {
        let (essai, analyse) = trois_copies();
        let zones = essai.zones();
        let (_, prets) = preparer(&analyse, &zones, les_trois(&analyse)).unwrap();
        let bilan = envoyer(
            &analyse,
            &zones,
            &prets,
            |_| panic!("rien ne part"),
            |a| a.relus > 0,
        );
        assert!(bilan.annule && bilan.partis.is_empty());
        assert_eq!(copies(&analyse), [3]);
    }

    #[test]
    fn un_apercu_ne_sert_qu_une_fois() {
        let garde = |numero| {
            garder(Preparation {
                numero,
                analyse: 1,
                prets: Vec::new(),
            });
        };
        garde(41);
        assert!(reprendre(40).is_err());
        assert!(reprendre(41).is_ok());
        assert!(reprendre(41).is_err());
        garde(42);
        garde(43);
        assert!(reprendre(42).is_err(), "un aperçu plus récent l'a remplacé");
    }
}
