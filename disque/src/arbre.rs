//! L'arbre d'une analyse : un nœud par dossier, dans un seul tableau. Les fichiers n'y sont pas gardés un par un, seuls
//! leurs totaux le sont : un disque entier tient ainsi dans quelques dizaines de mégaoctets.
//!
//! Les enfants d'un dossier se suivent dans le tableau et viennent toujours après lui : les totaux se remontent en une
//! passe, de la fin vers le début.

use serde::{Deserialize, Serialize};

use crate::recherche::Trouve;

/// Le numéro d'un dossier dans l'arbre ; la racine est 0.
pub type Id = u32;

/// La racine de l'arbre.
pub const RACINE: Id = 0;

/// Ce qu'un dossier contient directement, lu en une fois.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Directs {
    pub taille: u64,
    pub place: u64,
    pub modifie: i64,
    pub fichiers: u32,
    pub liens: u32,
    pub illisible: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Totaux {
    taille: u64,
    place: u64,
    modifie: i64,
    fichiers: u32,
    dossiers: u32,
    liens: u32,
    illisibles: u32,
}

impl Totaux {
    /// Ajoute les totaux d'un sous-dossier, lui compris.
    fn ajouter(&mut self, enfant: &Self) {
        self.taille = self.taille.saturating_add(enfant.taille);
        self.place = self.place.saturating_add(enfant.place);
        self.modifie = self.modifie.max(enfant.modifie);
        self.fichiers = self.fichiers.saturating_add(enfant.fichiers);
        self.dossiers = self.dossiers.saturating_add(enfant.dossiers).saturating_add(1);
        self.liens = self.liens.saturating_add(enfant.liens);
        self.illisibles = self.illisibles.saturating_add(enfant.illisibles);
    }

    /// Reste-t-il quelque chose à montrer, une fois les fichiers choisis ?
    fn garde(&self) -> bool {
        self.fichiers > 0 || self.illisibles > 0
    }
}

#[derive(Debug)]
struct Noeud {
    parent: Id,
    premier_enfant: Id,
    enfants: u32,
    nom_debut: u32,
    nom_longueur: u32,
    /// Envoyé à la corbeille depuis l'analyse : il ne se montre plus, son numéro ne sert pas à un autre.
    retire: bool,
    directs: Directs,
    totaux: Totaux,
}

/// Les noms des sous-dossiers d'un dossier, mis bout à bout le temps de sa lecture.
#[derive(Default)]
pub struct Noms {
    texte: Vec<u16>,
    longueurs: Vec<u32>,
}

impl Noms {
    pub fn vider(&mut self) {
        self.texte.clear();
        self.longueurs.clear();
    }

    pub fn ajouter(&mut self, nom: &[u16]) {
        // Un nom de Windows tient en 255 caractères : la conversion n'échoue pas.
        let Ok(longueur) = u32::try_from(nom.len()) else {
            return;
        };
        self.texte.extend_from_slice(nom);
        self.longueurs.push(longueur);
    }

    #[must_use]
    pub fn nombre(&self) -> usize {
        self.longueurs.len()
    }
}

/// Ce que mesure une ligne : la taille réelle des fichiers, ou la place qu'ils prennent sur le disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mesure {
    Taille,
    Place,
}

/// La colonne qui range les lignes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Colonne {
    Nom,
    Taille,
    Place,
    Fichiers,
    Modifie,
}

/// L'ordre demandé : du plus grand au plus petit, ou de A à Z ; `inverse` le renverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tri {
    pub colonne: Colonne,
    pub inverse: bool,
}

/// Ce qu'est une ligne montrée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GenreDeLigne {
    Dossier,
    /// Les fichiers posés directement dans le dossier, réunis.
    Fichiers,
    Fichier,
    /// Ce qui dépasse le nombre de lignes montrées, réuni.
    Reste,
}

/// Une ligne de l'explorateur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ligne {
    /// Le dossier lui-même ; pour les autres genres, celui qui les contient.
    pub id: Id,
    pub genre: GenreDeLigne,
    pub nom: String,
    pub taille: u64,
    pub place: u64,
    pub fichiers: u32,
    pub dossiers: u32,
    pub illisibles: u32,
    pub liens: u32,
    /// Le fichier modifié le plus récemment, en secondes Unix (0 : aucun).
    pub modifie: i64,
    pub ouvrable: bool,
    /// Combien d'éléments la ligne « reste » réunit ; 0 ailleurs.
    pub nombre: u32,
}

impl Ligne {
    /// Une ligne vide de ce genre.
    #[must_use]
    pub fn vide(id: Id, genre: GenreDeLigne) -> Self {
        Self {
            id,
            genre,
            nom: String::new(),
            taille: 0,
            place: 0,
            fichiers: 0,
            dossiers: 0,
            illisibles: 0,
            liens: 0,
            modifie: 0,
            ouvrable: false,
            nombre: 0,
        }
    }
}

/// Un dossier traversé pour en atteindre un autre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Etape {
    pub id: Id,
    pub nom: String,
}

/// L'arbre d'une analyse.
#[derive(Debug)]
pub struct Arbre {
    noeuds: Vec<Noeud>,
    noms: Vec<u16>,
    /// Plusieurs disques réunis sous une racine qui n'est pas un dossier (« Ce PC »).
    groupe: bool,
    /// Un filtre choisit les fichiers : un dossier où aucun n'est retenu ne se montre pas, sauf s'il est illisible.
    choisi: bool,
}

impl Arbre {
    /// Un arbre qui n'a que sa racine. `groupe` : la racine réunit des disques, son nom n'est pas un chemin.
    #[must_use]
    pub fn nouveau(racine: &[u16], groupe: bool) -> Self {
        let mut arbre = Self {
            noeuds: Vec::new(),
            noms: Vec::new(),
            groupe,
            choisi: false,
        };
        arbre.poser(RACINE, racine);
        arbre
    }

    fn poser(&mut self, parent: Id, nom: &[u16]) -> bool {
        let (Ok(nom_debut), Ok(nom_longueur)) = (u32::try_from(self.noms.len()), u32::try_from(nom.len()))
        else {
            return false;
        };
        self.noms.extend_from_slice(nom);
        self.noeuds.push(Noeud {
            parent,
            premier_enfant: RACINE,
            enfants: 0,
            nom_debut,
            nom_longueur,
            retire: false,
            directs: Directs::default(),
            totaux: Totaux::default(),
        });
        true
    }

    fn noeud(&self, id: Id) -> Option<&Noeud> {
        self.noeuds.get(usize::try_from(id).ok()?)
    }

    fn noeud_mut(&mut self, id: Id) -> Option<&mut Noeud> {
        self.noeuds.get_mut(usize::try_from(id).ok()?)
    }

    /// Range ce qu'un dossier contient, et ses sous-dossiers à la suite de l'arbre. Rend leurs numéros.
    pub fn remplir(&mut self, id: Id, directs: Directs, noms: &Noms) -> std::ops::Range<Id> {
        let premier = self.nombre();
        let mut debut = 0_usize;
        for longueur in &noms.longueurs {
            let fin = debut + usize::try_from(*longueur).unwrap_or(0);
            if !self.poser(id, noms.texte.get(debut..fin).unwrap_or_default()) {
                break;
            }
            debut = fin;
        }
        let apres = self.nombre();
        if let Some(noeud) = self.noeud_mut(id) {
            noeud.directs = directs;
            noeud.premier_enfant = premier;
            noeud.enfants = apres - premier;
        }
        premier..apres
    }

    fn nombre(&self) -> Id {
        Id::try_from(self.noeuds.len()).unwrap_or(Id::MAX)
    }

    /// Remonte les totaux de chaque dossier vers la racine. À faire une fois, l'analyse finie ou arrêtée. `choisi` : un
    /// filtre porte sur les fichiers, les dossiers où aucun n'est retenu ne comptent pas.
    pub fn totaliser(&mut self, choisi: bool) {
        self.choisi = choisi;
        for rang in (0..self.noeuds.len()).rev() {
            let Some(noeud) = self.noeuds.get_mut(rang) else {
                continue;
            };
            let d = noeud.directs;
            let t = &mut noeud.totaux;
            // Un fichier creux annonce la taille qu'il veut : une somme ne déborde jamais.
            t.taille = t.taille.saturating_add(d.taille);
            t.place = t.place.saturating_add(d.place);
            t.modifie = t.modifie.max(d.modifie);
            t.fichiers = t.fichiers.saturating_add(d.fichiers);
            t.liens = t.liens.saturating_add(d.liens);
            t.illisibles = t.illisibles.saturating_add(d.illisible.into());
            let (total, parent) = (*t, noeud.parent);
            if rang == 0 {
                break;
            }
            if choisi && !total.garde() {
                continue;
            }
            if let Some(p) = self.noeud_mut(parent).map(|p| &mut p.totaux) {
                p.ajouter(&total);
            }
        }
        self.noeuds.shrink_to_fit();
        self.noms.shrink_to_fit();
    }

    /// Retire un dossier et ce qu'il contient, partis du disque depuis l'analyse ; rien pour la racine ni pour un numéro
    /// inconnu. Les autres dossiers gardent leur numéro.
    pub fn retirer(&mut self, id: Id) {
        let Some(parent) = self.parent(id) else {
            return;
        };
        if let Some(noeud) = self.noeud_mut(id) {
            noeud.retire = true;
        }
        self.recompter(parent);
    }

    /// Remplace ce qu'un dossier contient directement, relu après le départ d'un de ses fichiers. Ses sous-dossiers ne
    /// changent pas.
    pub fn relire(&mut self, id: Id, directs: Directs) {
        if let Some(noeud) = self.noeud_mut(id) {
            noeud.directs = directs;
            self.recompter(id);
        }
    }

    /// Refait les totaux d'un dossier et de ceux qui le contiennent.
    fn recompter(&mut self, mut id: Id) {
        loop {
            let d = self.directs(id);
            let mut total = Totaux {
                taille: d.taille,
                place: d.place,
                modifie: d.modifie,
                fichiers: d.fichiers,
                dossiers: 0,
                liens: d.liens,
                illisibles: d.illisible.into(),
            };
            for enfant in self.enfants(id).filter_map(|e| self.noeud(e)) {
                total.ajouter(&enfant.totaux);
            }
            if let Some(noeud) = self.noeud_mut(id) {
                noeud.totaux = total;
            }
            match self.parent(id) {
                Some(parent) => id = parent,
                None => return,
            }
        }
    }

    /// Le dossier et tous ceux qui le contiennent sont-ils encore dans l'analyse ?
    fn present(&self, id: Id) -> bool {
        let mut courant = Some(id);
        while let Some(noeud) = courant.map(|c| self.noeud(c)) {
            if noeud.is_none_or(|n| n.retire) {
                return false;
            }
            courant = courant.and_then(|c| self.parent(c));
        }
        true
    }

    /// `id` est-il ce dossier, ou dedans ?
    #[must_use]
    pub fn est_dans(&self, id: Id, dossier: Id) -> bool {
        let mut courant = Some(id);
        while let Some(c) = courant {
            if c == dossier {
                return true;
            }
            courant = self.parent(c);
        }
        false
    }

    /// Ce que l'arbre prend en mémoire, en octets.
    #[must_use]
    pub fn memoire(&self) -> usize {
        self.noeuds.capacity() * size_of::<Noeud>() + self.noms.capacity() * size_of::<u16>()
    }

    fn nom(&self, noeud: &Noeud) -> &[u16] {
        let debut = usize::try_from(noeud.nom_debut).unwrap_or(usize::MAX);
        let longueur = usize::try_from(noeud.nom_longueur).unwrap_or(0);
        self.noms
            .get(debut..debut.saturating_add(longueur))
            .unwrap_or_default()
    }

    /// Le chemin complet d'un dossier ; rien pour un numéro inconnu, un dossier retiré, ni « Ce PC », qui n'est pas un
    /// dossier.
    #[must_use]
    pub fn chemin(&self, id: Id) -> Option<Vec<u16>> {
        const SEPARATEUR: u16 = b'\\' as u16;
        if (self.groupe && id == RACINE) || !self.present(id) {
            return None;
        }
        let mut lignee = Vec::new();
        let mut courant = id;
        loop {
            let noeud = self.noeud(courant)?;
            lignee.push(self.nom(noeud));
            // Sous « Ce PC », le premier niveau porte déjà le chemin entier du disque.
            if courant == RACINE || (self.groupe && noeud.parent == RACINE) {
                break;
            }
            courant = noeud.parent;
        }
        let mut chemin = Vec::with_capacity(lignee.iter().map(|n| n.len() + 1).sum());
        for nom in lignee.iter().rev() {
            if !chemin.is_empty() && chemin.last() != Some(&SEPARATEUR) {
                chemin.push(SEPARATEUR);
            }
            chemin.extend_from_slice(nom);
        }
        Some(chemin)
    }

    /// Les sous-dossiers d'un dossier qui se montrent ; rien pour un numéro inconnu.
    pub(crate) fn enfants(&self, id: Id) -> impl Iterator<Item = Id> {
        let bornes = self.noeud(id).map_or(0..0, |n| {
            n.premier_enfant..n.premier_enfant.saturating_add(n.enfants)
        });
        bornes.filter(|e| {
            self.noeud(*e)
                .is_some_and(|n| !n.retire && (!self.choisi || n.totaux.garde()))
        })
    }

    /// Ce que pèse un dossier avec tout son contenu.
    pub(crate) fn poids(&self, id: Id, mesure: Mesure) -> u64 {
        self.noeud(id).map_or(0, |n| match mesure {
            Mesure::Taille => n.totaux.taille,
            Mesure::Place => n.totaux.place,
        })
    }

    /// Le dossier qui contient celui-ci ; rien pour la racine ni pour un numéro inconnu.
    #[must_use]
    pub fn parent(&self, id: Id) -> Option<Id> {
        self.noeud(id).filter(|_| id != RACINE).map(|n| n.parent)
    }

    /// Un dossier, tel qu'une recherche le trouve.
    pub(crate) fn trouve(&self, id: Id) -> Option<Trouve> {
        self.noeud(id).map(|n| Trouve {
            taille: n.totaux.taille,
            place: n.totaux.place,
            modifie: n.totaux.modifie,
            dossier: id,
            fichier: false,
            nom: self.nom(n).into(),
        })
    }

    /// Ce qu'un dossier contient directement.
    pub(crate) fn directs(&self, id: Id) -> Directs {
        self.noeud(id).map(|n| n.directs).unwrap_or_default()
    }

    /// Les dossiers traversés de la racine jusqu'à celui-ci, compris ; rien pour un numéro inconnu ou un dossier retiré.
    #[must_use]
    pub fn fil(&self, id: Id) -> Option<Vec<Etape>> {
        if !self.present(id) {
            return None;
        }
        let mut fil = Vec::new();
        let mut courant = id;
        loop {
            let noeud = self.noeud(courant)?;
            fil.push(Etape {
                id: courant,
                nom: String::from_utf16_lossy(self.nom(noeud)),
            });
            if courant == RACINE {
                break;
            }
            courant = noeud.parent;
        }
        fil.reverse();
        Some(fil)
    }

    /// La ligne d'un dossier ; rien pour un numéro inconnu ou un dossier retiré.
    #[must_use]
    pub fn ligne(&self, id: Id) -> Option<Ligne> {
        let noeud = self.noeud(id).filter(|_| self.present(id))?;
        let t = noeud.totaux;
        Some(Ligne {
            nom: String::from_utf16_lossy(self.nom(noeud)),
            taille: t.taille,
            place: t.place,
            fichiers: t.fichiers,
            dossiers: t.dossiers,
            illisibles: t.illisibles,
            liens: t.liens,
            modifie: t.modifie,
            ouvrable: t.dossiers > 0 || noeud.directs.fichiers > 0,
            ..Ligne::vide(id, GenreDeLigne::Dossier)
        })
    }

    /// Les sous-dossiers d'un dossier, et une ligne pour les fichiers posés directement dedans ; rien pour un numéro
    /// inconnu. Le sous-dossier `choisi` se montre même au-delà de la limite.
    #[must_use]
    pub fn contenu(
        &self,
        id: Id,
        mesure: Mesure,
        tri: Tri,
        limite: usize,
        choisi: Option<Id>,
    ) -> Option<Vec<Ligne>> {
        let noeud = self.noeud(id).filter(|_| self.present(id))?;
        let mut lignes: Vec<Ligne> = self.enfants(id).filter_map(|e| self.ligne(e)).collect();
        let d = noeud.directs;
        if d.fichiers > 0 {
            lignes.push(Ligne {
                taille: d.taille,
                place: d.place,
                fichiers: d.fichiers,
                modifie: d.modifie,
                ouvrable: true,
                ..Ligne::vide(id, GenreDeLigne::Fichiers)
            });
        }
        trier(&mut lignes, mesure, tri);
        Some(limiter(lignes, limite, id, |l| {
            l.genre == GenreDeLigne::Dossier && Some(l.id) == choisi
        }))
    }
}

/// Range les lignes. À égalité, la plus lourde d'abord, puis de A à Z ; les fichiers réunis après les dossiers.
pub fn trier(lignes: &mut [Ligne], mesure: Mesure, tri: Tri) {
    lignes.sort_by_cached_key(|l| (l.genre == GenreDeLigne::Fichiers, l.nom.to_lowercase()));
    let poids = |l: &Ligne| match mesure {
        Mesure::Taille => l.taille,
        Mesure::Place => l.place,
    };
    lignes.sort_by_key(|l| std::cmp::Reverse(poids(l)));
    match tri.colonne {
        Colonne::Nom => {
            lignes.sort_by_cached_key(|l| (l.genre == GenreDeLigne::Fichiers, l.nom.to_lowercase()));
        }
        Colonne::Taille => lignes.sort_by_key(|l| std::cmp::Reverse(l.taille)),
        Colonne::Place => lignes.sort_by_key(|l| std::cmp::Reverse(l.place)),
        Colonne::Fichiers => lignes.sort_by_key(|l| std::cmp::Reverse(l.fichiers)),
        Colonne::Modifie => lignes.sort_by_key(|l| std::cmp::Reverse(l.modifie)),
    }
    if tri.inverse {
        lignes.reverse();
    }
}

/// Garde les `limite` premières lignes, et celle qui est choisie où qu'elle soit ; réunit les autres en une seule.
#[must_use]
pub fn limiter(
    mut lignes: Vec<Ligne>,
    limite: usize,
    parent: Id,
    choisie: impl Fn(&Ligne) -> bool,
) -> Vec<Ligne> {
    if lignes.len() <= limite {
        return lignes;
    }
    let rang = lignes.iter().skip(limite).position(choisie);
    let gardee = rang.map(|r| lignes.remove(limite + r));
    let mut reste = Ligne::vide(parent, GenreDeLigne::Reste);
    for l in lignes.drain(limite..) {
        reste.taille += l.taille;
        reste.place += l.place;
        reste.fichiers = reste.fichiers.saturating_add(l.fichiers);
        reste.dossiers = reste.dossiers.saturating_add(l.dossiers);
        reste.modifie = reste.modifie.max(l.modifie);
        reste.nombre = reste.nombre.saturating_add(1);
    }
    lignes.extend(gardee);
    if reste.nombre > 0 {
        lignes.push(reste);
    }
    lignes
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAR_TAILLE: Tri = Tri {
        colonne: Colonne::Taille,
        inverse: false,
    };

    fn utf16(texte: &str) -> Vec<u16> {
        texte.encode_utf16().collect()
    }

    fn noms(liste: &[&str]) -> Noms {
        let mut noms = Noms::default();
        for n in liste {
            noms.ajouter(&utf16(n));
        }
        noms
    }

    fn directs(taille: u64, fichiers: u32) -> Directs {
        Directs {
            taille,
            place: taille * 2,
            fichiers,
            modifie: i64::from(fichiers),
            ..Directs::default()
        }
    }

    /// Une racine avec « gros » (10 000 octets, dont 2 000 dans « profond »), « petit » et « vide ».
    fn exemple() -> Arbre {
        let mut a = Arbre::nouveau(&utf16(r"C:\essai"), false);
        assert_eq!(
            a.remplir(RACINE, directs(100, 1), &noms(&["petit", "gros", "vide"])),
            1..4
        );
        a.remplir(1, directs(10, 1), &noms(&[]));
        assert_eq!(a.remplir(2, directs(8000, 2), &noms(&["profond"])), 4..5);
        a.remplir(3, Directs::default(), &noms(&[]));
        a.remplir(
            4,
            Directs {
                illisible: true,
                liens: 2,
                ..directs(2000, 1)
            },
            &noms(&[]),
        );
        a.totaliser(false);
        a
    }

    fn resume(lignes: &[Ligne]) -> Vec<(GenreDeLigne, &str)> {
        lignes.iter().map(|l| (l.genre, l.nom.as_str())).collect()
    }

    #[test]
    fn les_totaux_remontent_jusqu_a_la_racine() {
        let racine = exemple().ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.place), (10_110, 20_220));
        assert_eq!((racine.fichiers, racine.dossiers), (5, 4));
        assert_eq!((racine.illisibles, racine.liens, racine.modifie), (1, 2, 2));
    }

    #[test]
    fn le_contenu_est_trie_et_les_fichiers_directs_reunis() {
        let a = exemple();
        let lignes = a.contenu(RACINE, Mesure::Taille, PAR_TAILLE, 100, None).unwrap();
        assert_eq!(
            resume(&lignes),
            [
                (GenreDeLigne::Dossier, "gros"),
                (GenreDeLigne::Fichiers, ""),
                (GenreDeLigne::Dossier, "petit"),
                (GenreDeLigne::Dossier, "vide"),
            ]
        );
        assert!(lignes[0].ouvrable);
        assert!(!lignes[3].ouvrable, "un dossier vide ne s'ouvre pas");
        let par_nom = Tri {
            colonne: Colonne::Nom,
            inverse: false,
        };
        let lignes = a.contenu(RACINE, Mesure::Taille, par_nom, 100, None).unwrap();
        assert_eq!(
            resume(&lignes),
            [
                (GenreDeLigne::Dossier, "gros"),
                (GenreDeLigne::Dossier, "petit"),
                (GenreDeLigne::Dossier, "vide"),
                (GenreDeLigne::Fichiers, ""),
            ]
        );
    }

    #[test]
    fn au_dela_de_la_limite_le_reste_est_reuni() {
        let lignes = exemple()
            .contenu(RACINE, Mesure::Place, PAR_TAILLE, 1, None)
            .unwrap();
        assert_eq!(
            resume(&lignes),
            [(GenreDeLigne::Dossier, "gros"), (GenreDeLigne::Reste, "")]
        );
        assert_eq!((lignes[1].taille, lignes[1].nombre), (110, 3));
    }

    #[test]
    fn le_dossier_choisi_se_montre_au_dela_de_la_limite() {
        let a = exemple();
        let vide = 3;
        let avec = |limite, choisi| {
            let lignes = a
                .contenu(RACINE, Mesure::Taille, PAR_TAILLE, limite, Some(choisi))
                .unwrap();
            let noms: Vec<String> = lignes.iter().map(|l| l.nom.clone()).collect();
            (noms, lignes.last().unwrap().nombre)
        };
        assert_eq!(
            avec(1, vide),
            (vec!["gros".into(), "vide".into(), String::new()], 2)
        );
        // Seul au-delà de la limite : rien ne reste à réunir. Déjà visible, ou inconnu : rien ne change.
        assert_eq!(avec(3, vide).0.last().unwrap(), "vide");
        assert_eq!(avec(1, 2).1, 3);
        assert_eq!(avec(1, 99).1, 3);
    }

    #[test]
    fn le_chemin_se_recompose_et_un_numero_inconnu_n_en_a_pas() {
        let a = exemple();
        assert_eq!(a.chemin(4), Some(utf16(r"C:\essai\gros\profond")));
        assert_eq!(a.chemin(RACINE), Some(utf16(r"C:\essai")));
        assert_eq!(a.chemin(5), None);
        assert_eq!(a.chemin(Id::MAX), None);
        assert!(a.contenu(5, Mesure::Taille, PAR_TAILLE, 10, None).is_none());
    }

    #[test]
    fn le_fil_mene_de_la_racine_au_dossier() {
        let a = exemple();
        let fil: Vec<(Id, String)> = a.fil(4).unwrap().into_iter().map(|e| (e.id, e.nom)).collect();
        assert_eq!(
            fil,
            [
                (0, r"C:\essai".to_owned()),
                (2, "gros".to_owned()),
                (4, "profond".to_owned())
            ]
        );
        assert_eq!(a.fil(RACINE).unwrap().len(), 1);
        assert!(a.fil(5).is_none());
    }

    #[test]
    fn fichiers_choisis_les_dossiers_sans_aucun_ne_se_montrent_pas() {
        let mut a = Arbre::nouveau(&utf16(r"C:\"), false);
        a.remplir(RACINE, Directs::default(), &noms(&["films", "vide", "interdit"]));
        a.remplir(1, directs(10, 1), &noms(&["vide aussi"]));
        a.remplir(
            3,
            Directs {
                illisible: true,
                ..Directs::default()
            },
            &noms(&[]),
        );
        a.totaliser(true);
        let lignes = a.contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None).unwrap();
        assert_eq!(
            resume(&lignes),
            [
                (GenreDeLigne::Dossier, "films"),
                (GenreDeLigne::Dossier, "interdit")
            ]
        );
        assert_eq!((lignes[0].dossiers, lignes[0].ouvrable), (0, true));
        assert!(!lignes[1].ouvrable);
        assert_eq!(a.ligne(RACINE).unwrap().dossiers, 2);
    }

    #[test]
    fn un_dossier_retire_ne_compte_plus_nulle_part() {
        let mut a = exemple();
        a.retirer(4);
        let racine = a.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.place), (8110, 16_220));
        assert_eq!((racine.fichiers, racine.dossiers), (4, 3));
        assert_eq!((racine.illisibles, racine.liens, racine.modifie), (0, 0, 2));
        // Le dossier le plus récent parti, la date de son parent recule.
        a.retirer(2);
        let racine = a.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.dossiers, racine.modifie), (110, 2, 1));
        // Ni lui ni ce qu'il contenait ne se désignent plus ; les autres gardent leur numéro.
        for parti in [2, 4] {
            assert!(a.chemin(parti).is_none() && a.fil(parti).is_none());
            assert!(a.carte(parti, Mesure::Taille).is_none());
            assert!(a.contenu(parti, Mesure::Taille, PAR_TAILLE, 10, None).is_none());
        }
        assert_eq!(a.chemin(3), Some(utf16(r"C:\essai\vide")));
        let lignes = a.contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None).unwrap();
        assert!(lignes.iter().all(|l| l.nom != "gros"));
    }

    #[test]
    fn la_racine_et_un_numero_inconnu_ne_se_retirent_pas() {
        let mut a = exemple();
        a.retirer(RACINE);
        a.retirer(99);
        assert_eq!(a.ligne(RACINE).unwrap().taille, 10_110);
    }

    #[test]
    fn un_dossier_relu_change_les_totaux_au_dessus() {
        let mut a = exemple();
        a.relire(4, directs(500, 1));
        let racine = a.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.fichiers, racine.illisibles), (8610, 5, 0));
        assert_eq!(a.ligne(2).unwrap().taille, 8500);
        a.relire(99, directs(1, 1));
        assert_eq!(a.ligne(RACINE).unwrap().taille, 8610);
    }

    #[test]
    fn fichiers_choisis_un_dossier_vide_par_un_depart_ne_se_montre_plus() {
        let mut a = Arbre::nouveau(&utf16(r"C:\"), false);
        a.remplir(RACINE, Directs::default(), &noms(&["films", "photos"]));
        a.remplir(1, directs(10, 1), &noms(&[]));
        a.remplir(2, directs(20, 2), &noms(&[]));
        a.totaliser(true);
        a.relire(1, Directs::default());
        let racine = a.ligne(RACINE).unwrap();
        assert_eq!((racine.taille, racine.dossiers), (20, 1));
        let lignes = a.contenu(RACINE, Mesure::Taille, PAR_TAILLE, 10, None).unwrap();
        assert_eq!(resume(&lignes), [(GenreDeLigne::Dossier, "photos")]);
    }

    #[test]
    fn un_dossier_se_sait_dans_un_autre() {
        let a = exemple();
        assert!(a.est_dans(4, 2) && a.est_dans(4, RACINE) && a.est_dans(4, 4));
        assert!(!a.est_dans(2, 4) && !a.est_dans(1, 2) && !a.est_dans(99, 2));
    }

    #[test]
    fn sous_ce_pc_chaque_disque_garde_son_chemin() {
        let mut a = Arbre::nouveau(&utf16("Ce PC"), true);
        a.remplir(RACINE, Directs::default(), &noms(&[r"C:\", r"D:\"]));
        a.remplir(2, Directs::default(), &noms(&["Jeux"]));
        a.totaliser(false);
        assert_eq!(a.chemin(RACINE), None, "« Ce PC » n'est pas un dossier");
        assert_eq!(a.chemin(1), Some(utf16(r"C:\")));
        assert_eq!(a.chemin(3), Some(utf16(r"D:\Jeux")));
    }

    #[test]
    fn un_nom_que_l_utf8_ne_sait_pas_ecrire_garde_son_chemin() {
        let isole = [0xD800_u16, u16::from(b'a')];
        let mut noms = Noms::default();
        noms.ajouter(&isole);
        let mut a = Arbre::nouveau(&utf16(r"C:\"), false);
        a.remplir(RACINE, Directs::default(), &noms);
        a.totaliser(false);
        assert!(a.chemin(1).unwrap().ends_with(&isole));
    }

    #[test]
    fn une_somme_de_tailles_enormes_ne_deborde_pas() {
        let mut arbre = Arbre::nouveau(&"C:\\".encode_utf16().collect::<Vec<_>>(), false);
        let mut noms = Noms::default();
        noms.ajouter(&[65]);
        let enorme = Directs {
            taille: u64::MAX,
            place: u64::MAX,
            fichiers: u32::MAX,
            ..Directs::default()
        };
        for e in arbre.remplir(RACINE, enorme, &noms) {
            arbre.remplir(e, enorme, &Noms::default());
        }
        arbre.totaliser(false);
        assert_eq!(
            arbre.ligne(RACINE).map(|l| (l.taille, l.fichiers)),
            Some((u64::MAX, u32::MAX))
        );
    }
}
