//! Les fichiers identiques d'une analyse, en trois passes pour ne lire que le nécessaire : même taille, puis même début
//! et même fin, puis même SHA-256 sur tout le contenu. Lecture seule, arrêt à tout moment.
//!
//! Deux noms d'un même fichier (lien physique) ne sont pas deux copies. Un fichier resté en ligne n'est jamais ouvert :
//! le lire le téléchargerait. Une copie que [`Garde`] tient reste telle quelle tant qu'une autre part.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ID_INFO, FileIdInfo, GetFileInformationByHandle,
    GetFileInformationByHandleEx,
};

use crate::analyse::OUVRIERS;
use crate::arbre::{Arbre, Id};
use crate::filtre::Filtre;
use crate::lecture::{Genre, Lecteur, chemin_exact, contenu_en_ligne};

/// Ce qui se lit au début et à la fin d'un fichier pour la deuxième passe. Un fichier plus court que les deux se lit
/// en entier dès cette passe.
const BOUT: u64 = 64 * 1024;

/// Combien de fichiers se lisent à la fois : assez pour un SSD, pas trop pour un disque dur.
const LECTEURS: usize = 4;

const TAMPON: usize = 1024 * 1024;

const PARTAGE_LECTURE: u32 = 1;
const PARTAGE_ENTIER: u32 = 1 | 2 | 4;
/// Lire d'un bout à l'autre, sans rappeler un contenu rangé ailleurs.
const DRAPEAUX: u32 = 0x0800_0000 | 0x0010_0000;

/// Le SHA-256 d'un contenu.
pub type Empreinte = [u8; 32];

/// Ce qu'une lecture dit d'un fichier.
type Lu = (Empreinte, Marque);

/// Des copies avec leur chemin, qui les range.
type Rangees = Vec<(Vec<u16>, Copie)>;

/// Pourquoi un fichier ne se lit pas jusqu'au bout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ecart {
    /// Il n'est plus là.
    Absent,
    /// Il ne s'ouvre pas, ou un autre programme le tient.
    Illisible,
    /// Il n'est plus celui, ou plus tel, qu'il a été lu.
    Change,
    /// Son contenu n'est pas sur le PC.
    EnLigne,
    /// La personne a annulé.
    Arrete,
}

impl From<std::io::Error> for Ecart {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            ErrorKind::NotFound => Self::Absent,
            ErrorKind::UnexpectedEof => Self::Change,
            _ => Self::Illisible,
        }
    }
}

/// Ce qui désigne un fichier sur le disque, quel que soit le nom par lequel on y arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Identite {
    volume: u64,
    fichier: [u8; 16],
}

/// Un fichier tel qu'il a été lu : le même, avec la même taille et la même date, à cent nanosecondes près.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marque {
    identite: Identite,
    taille: u64,
    date: u64,
}

/// Un fichier ouvert en lecture.
struct Ouvert {
    fichier: File,
    marque: Marque,
}

impl Ouvert {
    /// `partage` : ce que les autres programmes gardent le droit de faire pendant ce temps.
    fn nouveau(chemin: &[u16], partage: u32) -> Result<Self, Ecart> {
        let chemin = PathBuf::from(OsString::from_wide(&chemin_exact(chemin)));
        let fichier = OpenOptions::new()
            .read(true)
            .share_mode(partage)
            .custom_flags(DRAPEAUX)
            .open(chemin)?;
        let marque = marquer(&fichier)?;
        Ok(Self { fichier, marque })
    }

    /// Le SHA-256 de tout le contenu. `suivre` reçoit chaque nombre d'octets lus, et dit s'il faut s'arrêter.
    fn empreinte(
        &mut self,
        tampon: &mut [u8],
        suivre: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Empreinte, Ecart> {
        self.fichier.seek(SeekFrom::Start(0))?;
        let (mut sha, mut lus) = (Sha256::new(), 0_u64);
        loop {
            let n = self.fichier.read(tampon)?;
            let Some(morceau) = tampon.get(..n).filter(|m| !m.is_empty()) else {
                break;
            };
            sha.update(morceau);
            let n = en_u64(n);
            lus += n;
            if suivre(n) {
                return Err(Ecart::Arrete);
            }
        }
        if lus != self.marque.taille {
            return Err(Ecart::Change);
        }
        self.inchange()?;
        Ok(sha.finalize().into())
    }

    /// Le SHA-256 du début et de la fin.
    fn bouts(&mut self, tampon: &mut [u8]) -> Result<Empreinte, Ecart> {
        let bout = usize::try_from(BOUT)
            .ok()
            .and_then(|b| tampon.get_mut(..b))
            .ok_or(Ecart::Illisible)?;
        let mut sha = Sha256::new();
        for debut in [0, self.marque.taille.saturating_sub(BOUT)] {
            self.fichier.seek(SeekFrom::Start(debut))?;
            self.fichier.read_exact(bout)?;
            sha.update(&*bout);
        }
        self.inchange()?;
        Ok(sha.finalize().into())
    }

    /// Personne ne l'a réécrit pendant sa lecture.
    fn inchange(&self) -> Result<(), Ecart> {
        if marquer(&self.fichier)? == self.marque {
            Ok(())
        } else {
            Err(Ecart::Change)
        }
    }
}

fn marquer(fichier: &File) -> Result<Marque, Ecart> {
    let infos = fichier.metadata()?;
    if !infos.is_file() {
        return Err(Ecart::Change);
    }
    if contenu_en_ligne(infos.file_attributes()) {
        return Err(Ecart::EnLigne);
    }
    Ok(Marque {
        identite: identifier(fichier).ok_or(Ecart::Illisible)?,
        taille: infos.file_size(),
        date: infos.last_write_time(),
    })
}

/// Rien si Windows ne sait pas le dire : deux noms pourraient alors mener au même fichier.
fn identifier(fichier: &File) -> Option<Identite> {
    let poignee = HANDLE(fichier.as_raw_handle());
    let mut large = FILE_ID_INFO::default();
    let octets = u32::try_from(size_of::<FILE_ID_INFO>()).ok()?;
    // SAFETY : la poignée est celle d'un fichier ouvert ; `large` est à nous, et sa taille est passée avec lui.
    #[allow(unsafe_code)]
    let lu = unsafe { GetFileInformationByHandleEx(poignee, FileIdInfo, (&raw mut large).cast(), octets) };
    if lu.is_ok() {
        return Some(Identite {
            volume: large.VolumeSerialNumber,
            fichier: large.FileId.Identifier,
        });
    }
    // FAT et exFAT ne connaissent que l'ancien numéro.
    let mut infos = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY : la même poignée ; `infos` est à nous.
    #[allow(unsafe_code)]
    unsafe { GetFileInformationByHandle(poignee, &raw mut infos) }.ok()?;
    let numero = (u128::from(infos.nFileIndexHigh) << 32) | u128::from(infos.nFileIndexLow);
    Some(Identite {
        volume: infos.dwVolumeSerialNumber.into(),
        fichier: numero.to_le_bytes(),
    })
}

/// Le fichier tel qu'il est maintenant.
///
/// # Errors
/// Il ne s'ouvre pas, ou son contenu est resté en ligne.
pub fn marque(chemin: &[u16]) -> Result<Marque, Ecart> {
    Ouvert::nouveau(chemin, PARTAGE_ENTIER).map(|o| o.marque)
}

/// Une copie relue et tenue ouverte : tant qu'elle l'est, aucun programme ne la change, ne la déplace ni ne la supprime.
pub struct Garde {
    _ouvert: Ouvert,
}

impl Garde {
    /// Ouvre cette copie, vérifie que c'est toujours celle de la recherche et relit tout son contenu. `suivre` reçoit
    /// chaque nombre d'octets lus, et dit s'il faut s'arrêter.
    ///
    /// # Errors
    /// Elle ne se tient pas, elle a changé, ou la lecture a été arrêtée.
    pub fn tenir(
        chemin: &[u16],
        copie: &Copie,
        empreinte: &Empreinte,
        suivre: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Self, Ecart> {
        let mut ouvert = Ouvert::nouveau(chemin, PARTAGE_LECTURE)?;
        if ouvert.marque != copie.marque {
            return Err(Ecart::Change);
        }
        if ouvert.empreinte(&mut vec![0; TAMPON], suivre)? != *empreinte {
            return Err(Ecart::Change);
        }
        Ok(Self { _ouvert: ouvert })
    }
}

/// Un des fichiers identiques.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copie {
    pub dossier: Id,
    pub nom: Box<[u16]>,
    pub place: u64,
    pub modifie: i64,
    /// Pourquoi elle reste à sa place, si elle est protégée.
    pub protegee: Option<&'static str>,
    pub marque: Marque,
}

/// Des fichiers au contenu identique, deux au moins, le plus ancien d'abord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Groupe {
    pub empreinte: Empreinte,
    pub taille: u64,
    pub copies: Vec<Copie>,
}

impl Groupe {
    /// Ce qui se récupère en gardant une seule copie, ou toutes celles qui sont protégées : taille réelle, puis place.
    #[must_use]
    pub fn recuperable(&self) -> (u64, u64) {
        let libres = || self.copies.iter().filter(|c| c.protegee.is_none());
        let somme = libres().map(|c| c.place).fold(0, u64::saturating_add);
        let (nombre, gardee) = if libres().count() == self.copies.len() {
            (
                libres().count().saturating_sub(1),
                libres().map(|c| c.place).max(),
            )
        } else {
            (libres().count(), None)
        };
        (
            self.taille.saturating_mul(en_u64(nombre)),
            somme.saturating_sub(gardee.unwrap_or(0)),
        )
    }
}

/// Où en est la recherche, lu pendant qu'elle tourne.
#[derive(Debug, Default)]
pub struct Suivi {
    /// La passe en cours, de 0 à 2.
    pub passe: AtomicUsize,
    /// Des dossiers à la première passe, des octets ensuite.
    pub faits: AtomicU64,
    pub total: AtomicU64,
    /// Les fichiers assez gros pour compter.
    pub candidats: AtomicU64,
}

impl Suivi {
    fn passer(&self, passe: usize, total: u64) {
        self.faits.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.passe.store(passe, Ordering::Relaxed);
    }
}

/// Ce qu'une recherche rend.
#[derive(Debug, Default)]
pub struct Resultat {
    /// Ceux qui rendent le plus de place d'abord. Aucun si la recherche a été arrêtée : rien n'était encore sûr.
    pub groupes: Vec<Groupe>,
    /// Les dossiers et les fichiers qui n'ont pas pu être lus, ou qui changeaient pendant leur lecture.
    pub illisibles: u64,
    /// Les fichiers restés en ligne, laissés de côté.
    pub en_ligne: u64,
}

/// Un fichier assez gros, avant de savoir s'il a un double.
struct Candidat {
    dossier: Id,
    nom: Box<[u16]>,
    taille: u64,
    place: u64,
    modifie: i64,
    protegee: Option<&'static str>,
    /// Ce que la dernière passe en a lu.
    lu: Option<Lu>,
}

impl Candidat {
    fn chemin(&self, arbre: &Arbre) -> Option<Vec<u16>> {
        arbre.chemin(self.dossier).map(|d| dans(&d, &self.nom))
    }
}

/// Pour un dossier et les noms de ses fichiers, pourquoi chacun est protégé, ou rien s'il peut partir.
pub type Proteger<'a> = dyn Fn(&[u16], &[&[u16]]) -> Vec<Option<&'static str>> + Sync + 'a;

/// Ce que l'on cherche, et où.
#[derive(Clone, Copy)]
pub struct Demande<'a> {
    pub dossier: Id,
    /// En octets ; un fichier vide ne compte jamais.
    pub taille_min: u64,
    /// Les filtres de l'analyse.
    pub filtre: &'a Filtre,
    pub proteger: &'a Proteger<'a>,
}

/// Cherche les fichiers identiques dans un dossier de l'analyse et tout ce qu'il contient. Un groupe dont toutes les
/// copies sont protégées ne se lit pas. Ne rend la main qu'à la fin, ou `arret` levé.
#[must_use]
pub fn chercher_les_doublons(
    arbre: &Arbre,
    demande: &Demande<'_>,
    suivi: &Suivi,
    arret: &AtomicBool,
) -> Resultat {
    let mut resultat = Resultat::default();
    let arrete = || arret.load(Ordering::Relaxed);
    let tous = inventorier(arbre, demande, suivi, arret, &mut resultat);
    let mut restants = memes(tous, |c| Some(c.taille));
    for entiere in [false, true] {
        if arrete() {
            return resultat;
        }
        restants = lire(arbre, restants, entiere, suivi, arret, &mut resultat);
        restants = memes(restants, |c| c.lu.map(|(empreinte, _)| (c.taille, empreinte)));
    }
    if !arrete() {
        resultat.groupes = grouper(arbre, restants);
    }
    resultat
}

/// Garde les candidats qui partagent leur clé avec un autre, sauf si tous sont protégés.
fn memes<C: Eq + std::hash::Hash>(
    candidats: Vec<Candidat>,
    cle: impl Fn(&Candidat) -> Option<C>,
) -> Vec<Candidat> {
    let mut comptes: HashMap<C, (usize, bool)> = HashMap::new();
    for c in &candidats {
        if let Some(cle) = cle(c) {
            let compte = comptes.entry(cle).or_default();
            compte.0 += 1;
            compte.1 |= c.protegee.is_none();
        }
    }
    candidats
        .into_iter()
        .filter(|c| {
            cle(c)
                .and_then(|cle| comptes.get(&cle))
                .is_some_and(|(nombre, libre)| *nombre > 1 && *libre)
        })
        .collect()
}

/// Partage un travail entre plusieurs fils, et réunit ce que chacun a fait.
fn partager<T: Send>(fils: usize, travail: impl Fn(&mut T) + Sync, neuf: impl Fn() -> T + Sync) -> Vec<T> {
    std::thread::scope(|portee| {
        let ouvriers: Vec<_> = (0..fils)
            .map(|_| {
                portee.spawn(|| {
                    let mut sien = neuf();
                    travail(&mut sien);
                    sien
                })
            })
            .collect();
        ouvriers
            .into_iter()
            .map(|o| {
                o.join()
                    .unwrap_or_else(|panique| std::panic::resume_unwind(panique))
            })
            .collect()
    })
}

/// La première passe : relit les dossiers, avec les filtres de l'analyse, et garde les fichiers assez gros.
fn inventorier(
    arbre: &Arbre,
    demande: &Demande<'_>,
    suivi: &Suivi,
    arret: &AtomicBool,
    resultat: &mut Resultat,
) -> Vec<Candidat> {
    let taille_min = demande.taille_min.max(1);
    let (mut dossiers, mut pile) = (Vec::new(), vec![demande.dossier]);
    while let Some(id) = pile.pop() {
        dossiers.push(id);
        pile.extend(arbre.enfants(id));
    }
    suivi.passer(0, en_u64(dossiers.len()));
    let prochain = AtomicUsize::new(0);
    let travail = |(siens, illisibles, en_ligne): &mut (Vec<Candidat>, u64, u64)| {
        let mut lecteur = Lecteur::default();
        while !arret.load(Ordering::Relaxed)
            && let Some(id) = dossiers.get(prochain.fetch_add(1, Ordering::Relaxed))
        {
            // « Ce PC » n'est pas un dossier : il n'a pas de chemin.
            if let Some(chemin) = arbre.chemin(*id) {
                let debut = siens.len();
                let lu = lecteur.lire(&chemin, &mut |e| {
                    if e.genre != Genre::Fichier
                        || e.taille < taille_min
                        || !demande.filtre.garde_le_fichier(&e)
                    {
                        return;
                    }
                    if e.en_ligne {
                        *en_ligne += 1;
                        return;
                    }
                    siens.push(Candidat {
                        dossier: *id,
                        nom: e.nom.into(),
                        taille: e.taille,
                        place: e.place,
                        modifie: e.modifie,
                        protegee: None,
                        lu: None,
                    });
                });
                *illisibles += u64::from(lu.is_err());
                let nouveaux = siens.get_mut(debut..).unwrap_or_default();
                if !nouveaux.is_empty() {
                    let noms: Vec<&[u16]> = nouveaux.iter().map(|c| &*c.nom).collect();
                    let raisons = (demande.proteger)(&chemin, &noms);
                    for (c, raison) in nouveaux.iter_mut().zip(raisons) {
                        c.protegee = raison;
                    }
                    suivi
                        .candidats
                        .fetch_add(en_u64(nouveaux.len()), Ordering::Relaxed);
                }
            }
            suivi.faits.fetch_add(1, Ordering::Relaxed);
        }
    };
    let mut tous = Vec::new();
    for (siens, illisibles, en_ligne) in partager(OUVRIERS.min(dossiers.len()), travail, Default::default) {
        tous.extend(siens);
        resultat.illisibles += illisibles;
        resultat.en_ligne += en_ligne;
    }
    tous
}

/// Les deux passes qui ouvrent les fichiers : les bouts, puis tout le contenu. Un fichier que la passe d'avant a déjà lu
/// en entier ne se relit pas. Rend ceux qui se sont lus.
fn lire(
    arbre: &Arbre,
    candidats: Vec<Candidat>,
    entiere: bool,
    suivi: &Suivi,
    arret: &AtomicBool,
    resultat: &mut Resultat,
) -> Vec<Candidat> {
    let (mut gardes, a_lire): (Vec<_>, Vec<_>) = candidats
        .into_iter()
        .partition(|c| entiere && c.taille <= 2 * BOUT);
    let poids = |c: &Candidat| if entiere { c.taille } else { c.taille.min(2 * BOUT) };
    suivi.passer(
        1 + usize::from(entiere),
        a_lire.iter().map(poids).fold(0, u64::saturating_add),
    );
    let prochain = AtomicUsize::new(0);
    let travail = |lus: &mut Vec<(usize, Result<Lu, Ecart>)>| {
        let mut tampon = vec![0; TAMPON];
        while !arret.load(Ordering::Relaxed) {
            let rang = prochain.fetch_add(1, Ordering::Relaxed);
            let Some(c) = a_lire.get(rang) else { break };
            let mut faits = 0;
            let lu = c.chemin(arbre).ok_or(Ecart::Absent).and_then(|chemin| {
                lire_un(&chemin, c, entiere, &mut tampon, &mut |n| {
                    faits += n;
                    suivi.faits.fetch_add(n, Ordering::Relaxed);
                    arret.load(Ordering::Relaxed)
                })
            });
            // Un fichier écarté compte comme fait : l'avancement va jusqu'au bout.
            suivi
                .faits
                .fetch_add(poids(c).saturating_sub(faits), Ordering::Relaxed);
            lus.push((rang, lu));
        }
    };
    let mut lus: HashMap<usize, Lu> = HashMap::new();
    for (rang, lu) in partager(LECTEURS.min(a_lire.len()), travail, Vec::new)
        .into_iter()
        .flatten()
    {
        match lu {
            Ok(lu) => {
                lus.insert(rang, lu);
            }
            Err(Ecart::EnLigne) => resultat.en_ligne += 1,
            Err(Ecart::Arrete) => {}
            Err(_) => resultat.illisibles += 1,
        }
    }
    gardes.extend(
        a_lire
            .into_iter()
            .enumerate()
            .filter_map(|(rang, c)| lus.remove(&rang).map(|lu| Candidat { lu: Some(lu), ..c })),
    );
    gardes
}

fn lire_un(
    chemin: &[u16],
    c: &Candidat,
    entiere: bool,
    tampon: &mut [u8],
    suivre: &mut dyn FnMut(u64) -> bool,
) -> Result<Lu, Ecart> {
    let mut ouvert = Ouvert::nouveau(chemin, PARTAGE_ENTIER)?;
    // Il doit être le même qu'au passage d'avant.
    if ouvert.marque.taille != c.taille || c.lu.is_some_and(|(_, marque)| marque != ouvert.marque) {
        return Err(Ecart::Change);
    }
    let empreinte = if entiere || c.taille <= 2 * BOUT {
        ouvert.empreinte(tampon, suivre)?
    } else {
        ouvert.bouts(tampon)?
    };
    Ok((empreinte, ouvert.marque))
}

/// Réunit les fichiers identiques, sans les liens physiques, et classe les groupes.
fn grouper(arbre: &Arbre, candidats: Vec<Candidat>) -> Vec<Groupe> {
    let mut par_contenu: HashMap<(u64, Empreinte), Rangees> = HashMap::new();
    for c in candidats {
        let (Some(chemin), Some((empreinte, marque))) = (c.chemin(arbre), c.lu) else {
            continue;
        };
        let copie = Copie {
            dossier: c.dossier,
            nom: c.nom,
            place: c.place,
            modifie: c.modifie,
            protegee: c.protegee,
            marque,
        };
        par_contenu
            .entry((c.taille, empreinte))
            .or_default()
            .push((chemin, copie));
    }
    let mut groupes: Vec<Groupe> = par_contenu
        .into_iter()
        .filter_map(|((taille, empreinte), mut copies)| {
            // De deux noms d'un même fichier, celui qui est protégé compte, sinon le premier dans l'ordre alphabétique.
            copies.sort_by(|(a, ca), (b, cb)| (ca.protegee.is_none(), a).cmp(&(cb.protegee.is_none(), b)));
            let mut vus = HashSet::new();
            copies.retain(|(_, c)| vus.insert(c.marque.identite));
            copies.sort_by(|(a, ca), (b, cb)| (ca.modifie, a).cmp(&(cb.modifie, b)));
            let copies: Vec<_> = copies.into_iter().map(|(_, c)| c).collect();
            let utile = copies.len() > 1 && copies.iter().any(|c| c.protegee.is_none());
            utile.then_some(Groupe {
                empreinte,
                taille,
                copies,
            })
        })
        .collect();
    groupes.sort_by(|a, b| (b.recuperable().0, a.empreinte).cmp(&(a.recuperable().0, b.empreinte)));
    groupes
}

fn dans(dossier: &[u16], nom: &[u16]) -> Vec<u16> {
    let separateur = u16::from(b'\\');
    let mut chemin = dossier.to_vec();
    if chemin.last() != Some(&separateur) {
        chemin.push(separateur);
    }
    chemin.extend_from_slice(nom);
    chemin
}

fn en_u64(nombre: usize) -> u64 {
    u64::try_from(nombre).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyse::{Cible, Compteurs, analyser};
    use crate::arbre::RACINE;
    use crate::filtre::Filtres;
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    /// Un contenu qui dépend de `graine`, pas de la taille : les débuts se ressemblent.
    fn contenu(graine: u8, octets: usize) -> Vec<u8> {
        (0..octets)
            .map(|i| graine.wrapping_add((i % 251) as u8))
            .collect()
    }

    fn ecrire(chemin: &Path, octets: &[u8], jours: u64) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, octets).unwrap();
        let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - jours * 86_400);
        File::options()
            .write(true)
            .open(chemin)
            .unwrap()
            .set_modified(date)
            .unwrap();
    }

    fn utf16(chemin: &Path) -> Vec<u16> {
        chemin.as_os_str().encode_wide().collect()
    }

    fn analyse(dossier: &Path) -> Arbre {
        let (compteurs, arret) = (Compteurs::default(), AtomicBool::new(false));
        analyser(
            Cible::Dossier(&utf16(dossier)),
            &Filtre::default(),
            &compteurs,
            &arret,
        )
        .0
    }

    fn libres(_: &[u16], noms: &[&[u16]]) -> Vec<Option<&'static str>> {
        vec![None; noms.len()]
    }

    fn chercher(arbre: &Arbre, taille_min: u64, proteger: &Proteger<'_>) -> Resultat {
        let (suivi, arret) = (Suivi::default(), AtomicBool::new(false));
        let demande = Demande {
            dossier: RACINE,
            taille_min,
            filtre: &Filtre::default(),
            proteger,
        };
        let resultat = chercher_les_doublons(arbre, &demande, &suivi, &arret);
        assert_eq!(
            suivi.faits.load(Ordering::Relaxed),
            suivi.total.load(Ordering::Relaxed),
            "l'avancement va jusqu'au bout"
        );
        resultat
    }

    fn noms(groupe: &Groupe) -> Vec<String> {
        groupe
            .copies
            .iter()
            .map(|c| String::from_utf16_lossy(&c.nom))
            .collect()
    }

    #[test]
    fn seuls_des_contenus_identiques_font_un_groupe() {
        let r = tempfile::tempdir().unwrap();
        let gros = contenu(1, 300_000);
        ecrire(&r.path().join("recent.bin"), &gros, 1);
        ecrire(&r.path().join("sous").join("ancien.bin"), &gros, 9);
        // Même taille, même début, même fin : seule la lecture entière les distingue.
        let mut milieu = gros.clone();
        milieu[150_000] ^= 1;
        ecrire(&r.path().join("milieu.bin"), &milieu, 5);
        ecrire(&r.path().join("autre.bin"), &contenu(2, 300_000), 5);
        ecrire(&r.path().join("petit-a.txt"), b"bonjour", 2);
        ecrire(&r.path().join("petit-b.txt"), b"bonjour", 2);
        ecrire(&r.path().join("petit-c.txt"), b"bonsoir", 2);
        ecrire(&r.path().join("vide-a"), b"", 2);
        ecrire(&r.path().join("vide-b"), b"", 2);
        let arbre = analyse(r.path());
        let trouves = chercher(&arbre, 0, &libres);
        assert_eq!((trouves.illisibles, trouves.en_ligne), (0, 0));
        let lus: Vec<_> = trouves.groupes.iter().map(noms).collect();
        // Le plus de place d'abord ; dans un groupe, le plus ancien d'abord ; un fichier vide ne compte pas.
        assert_eq!(
            lus,
            [["ancien.bin", "recent.bin"], ["petit-a.txt", "petit-b.txt"]]
        );
        assert_eq!(trouves.groupes[0].recuperable().0, 300_000);
        let attendu: Empreinte = Sha256::digest(&gros).into();
        assert_eq!(trouves.groupes[0].empreinte, attendu);
        assert_eq!(chercher(&arbre, 8, &libres).groupes.len(), 1, "trop petits");
    }

    #[test]
    fn la_limite_entre_petit_et_gros_ne_rate_rien() {
        let r = tempfile::tempdir().unwrap();
        let limite = usize::try_from(2 * BOUT).unwrap();
        for octets in [limite - 1, limite, limite + 1, TAMPON, TAMPON + 1] {
            for copie in ["a", "b"] {
                ecrire(
                    &r.path().join(format!("{octets}-{copie}")),
                    &contenu(3, octets),
                    1,
                );
            }
        }
        assert_eq!(chercher(&analyse(r.path()), 1, &libres).groupes.len(), 5);
    }

    #[test]
    fn deux_noms_d_un_meme_fichier_ne_sont_pas_deux_copies() {
        let r = tempfile::tempdir().unwrap();
        ecrire(&r.path().join("b.bin"), b"meme contenu", 1);
        fs::hard_link(r.path().join("b.bin"), r.path().join("a.bin")).unwrap();
        let arbre = analyse(r.path());
        assert!(chercher(&arbre, 1, &libres).groupes.is_empty());
        ecrire(&r.path().join("c.bin"), b"meme contenu", 0);
        let groupes = chercher(&arbre, 1, &libres).groupes;
        assert_eq!(noms(&groupes[0]), ["a.bin", "c.bin"]);
        // Le nom protégé tient lieu des deux.
        let protege = |_: &[u16], noms: &[&[u16]]| -> Vec<Option<&'static str>> {
            noms.iter()
                .map(|n| (String::from_utf16_lossy(n) == "b.bin").then_some("protégé"))
                .collect()
        };
        assert_eq!(
            noms(&chercher(&arbre, 1, &protege).groupes[0]),
            ["b.bin", "c.bin"]
        );
    }

    #[test]
    fn une_copie_protegee_compte_comme_gardee() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a", "b", "c"] {
            ecrire(&r.path().join(nom), &[7; 1000], 1);
        }
        let arbre = analyse(r.path());
        let sauf = |libre: &'static str| {
            move |_: &[u16], noms: &[&[u16]]| -> Vec<Option<&'static str>> {
                noms.iter()
                    .map(|n| (!libre.contains(&String::from_utf16_lossy(n))).then_some("protégé"))
                    .collect()
            }
        };
        assert_eq!(chercher(&arbre, 1, &libres).groupes[0].recuperable().0, 2000);
        assert_eq!(chercher(&arbre, 1, &sauf("bc")).groupes[0].recuperable().0, 2000);
        assert_eq!(chercher(&arbre, 1, &sauf("c")).groupes[0].recuperable().0, 1000);
        assert!(
            chercher(&arbre, 1, &sauf("")).groupes.is_empty(),
            "rien ne peut partir"
        );
    }

    #[test]
    fn un_nom_qui_finit_par_un_point_n_est_pas_celui_d_a_cote() {
        let r = tempfile::tempdir().unwrap();
        ecrire(&r.path().join("note"), b"un contenu", 1);
        let exact = |nom: &str| {
            let chemin = dans(&utf16(r.path()), &nom.encode_utf16().collect::<Vec<_>>());
            OsString::from_wide(&chemin_exact(&chemin))
        };
        fs::write(exact("note."), b"different!").unwrap();
        assert!(chercher(&analyse(r.path()), 1, &libres).groupes.is_empty());
        fs::write(exact("note."), b"un contenu").unwrap();
        assert_eq!(
            chercher(&analyse(r.path()), 1, &libres).groupes[0].copies.len(),
            2
        );
        fs::remove_file(exact("note.")).unwrap();
    }

    #[test]
    fn un_fichier_tenu_par_un_autre_programme_est_compte() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a", "b"] {
            ecrire(&r.path().join(nom), b"pareil", 1);
        }
        let arbre = analyse(r.path());
        let tenu = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(r.path().join("a"))
            .unwrap();
        let trouves = chercher(&arbre, 1, &libres);
        assert_eq!((trouves.groupes.len(), trouves.illisibles), (0, 1));
        drop(tenu);
        assert_eq!(chercher(&arbre, 1, &libres).groupes.len(), 1);
    }

    #[test]
    fn un_fichier_marque_hors_ligne_ne_s_ouvre_pas() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a", "b"] {
            ecrire(&r.path().join(nom), b"pareil", 1);
        }
        let attrib = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\attrib.exe");
        let fait = std::process::Command::new(attrib)
            .arg("+O")
            .arg(r.path().join("a"))
            .status()
            .unwrap();
        assert!(fait.success());
        let trouves = chercher(&analyse(r.path()), 1, &libres);
        assert_eq!(
            (trouves.groupes.len(), trouves.en_ligne, trouves.illisibles),
            (0, 1, 0)
        );
        assert_eq!(marque(&utf16(&r.path().join("a"))), Err(Ecart::EnLigne));
    }

    #[test]
    fn arretee_la_recherche_n_annonce_rien() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a", "b"] {
            ecrire(&r.path().join(nom), b"pareil", 1);
        }
        let arbre = analyse(r.path());
        let (suivi, arret) = (Suivi::default(), AtomicBool::new(true));
        let demande = Demande {
            dossier: RACINE,
            taille_min: 1,
            filtre: &Filtre::default(),
            proteger: &libres,
        };
        let trouves = chercher_les_doublons(&arbre, &demande, &suivi, &arret);
        assert!(trouves.groupes.is_empty());
    }

    #[test]
    fn un_filtre_de_l_analyse_vaut_aussi_pour_les_doublons() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a.iso", "b.iso", "a.tmp"] {
            ecrire(&r.path().join(nom), b"pareil", 1);
        }
        let filtre = Filtres {
            exclure: vec!["*.tmp".to_owned()],
            ..Filtres::default()
        }
        .preparer(0)
        .unwrap();
        let (suivi, arret) = (Suivi::default(), AtomicBool::new(false));
        let demande = Demande {
            dossier: RACINE,
            taille_min: 1,
            filtre: &filtre,
            proteger: &libres,
        };
        let trouves = chercher_les_doublons(&analyse(r.path()), &demande, &suivi, &arret);
        assert_eq!(noms(&trouves.groupes[0]), ["a.iso", "b.iso"]);
    }

    #[test]
    fn une_copie_gardee_est_relue_et_ne_bouge_plus() {
        let r = tempfile::tempdir().unwrap();
        for nom in ["a", "b"] {
            ecrire(&r.path().join(nom), &contenu(4, 3_000_000), 1);
        }
        let groupes = chercher(&analyse(r.path()), 1, &libres).groupes;
        let (a, copie, empreinte) = (r.path().join("a"), &groupes[0].copies[0], groupes[0].empreinte);
        let mut lus = 0;
        let garde = Garde::tenir(&utf16(&a), copie, &empreinte, &mut |n| {
            lus += n;
            false
        });
        assert!(garde.is_ok() && lus == 3_000_000);
        assert!(fs::remove_file(&a).is_err() && fs::rename(&a, r.path().join("z")).is_err());
        assert!(File::options().write(true).open(&a).is_err());
        assert!(fs::read(&a).is_ok(), "les autres programmes la lisent toujours");
        drop(garde);
        let tenir = |chemin: &Path, arret: bool| {
            Garde::tenir(&utf16(chemin), copie, &empreinte, &mut |_| arret).err()
        };
        assert_eq!(tenir(&a, true), Some(Ecart::Arrete));
        // L'autre copie n'est pas celle-ci, même identique.
        assert_eq!(tenir(&r.path().join("b"), false), Some(Ecart::Change));
        assert_eq!(tenir(&r.path().join("absent"), false), Some(Ecart::Absent));
        // Réécrite à la même date : seule la relecture le voit.
        let date = fs::metadata(&a).unwrap().modified().unwrap();
        let mut autre = contenu(4, 3_000_000);
        autre[1_500_000] ^= 1;
        fs::write(&a, autre).unwrap();
        File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(date)
            .unwrap();
        assert_eq!(tenir(&a, false), Some(Ecart::Change));
    }
}
