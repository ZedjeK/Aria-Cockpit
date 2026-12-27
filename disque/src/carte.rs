//! Les blocs de la carte et de l'anneau : un dossier et ce qu'il contient, sur quelques niveaux, les plus légers réunis.

use serde::Serialize;

use crate::arbre::{Arbre, GenreDeLigne, Id, Mesure};

/// Assez de détail pour s'orienter, assez peu de blocs pour rester fluide.
const PROFONDEUR: u32 = 4;
/// Un bloc de moins d'un millième du dossier montré rejoint les autres petits.
const PART_MIN: u64 = 1000;
const BLOCS_PAR_DOSSIER: usize = 60;

/// Un dossier, les fichiers posés dans un dossier, ou les éléments trop légers réunis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bloc {
    /// Le dossier lui-même ; pour les autres genres, celui qui les contient.
    pub id: Id,
    pub genre: GenreDeLigne,
    pub nom: String,
    pub poids: u64,
    pub fichiers: u32,
    /// Combien d'éléments un « reste » réunit ; 0 ailleurs.
    pub nombre: u32,
    pub ouvrable: bool,
    pub enfants: Vec<Bloc>,
}

impl Arbre {
    /// Les blocs d'un dossier, les plus lourds d'abord ; rien pour un numéro inconnu ou un dossier retiré.
    #[must_use]
    pub fn carte(&self, id: Id, mesure: Mesure) -> Option<Bloc> {
        self.ligne(id)?;
        Some(self.bloc(id, mesure, PROFONDEUR, self.poids(id, mesure) / PART_MIN))
    }

    fn bloc(&self, id: Id, mesure: Mesure, profondeur: u32, minimum: u64) -> Bloc {
        let ligne = self.ligne(id);
        let mut bloc = Bloc {
            id,
            genre: GenreDeLigne::Dossier,
            poids: self.poids(id, mesure),
            fichiers: ligne.as_ref().map_or(0, |l| l.fichiers),
            ouvrable: ligne.as_ref().is_some_and(|l| l.ouvrable),
            nom: ligne.map(|l| l.nom).unwrap_or_default(),
            nombre: 0,
            enfants: Vec::new(),
        };
        if profondeur == 0 {
            return bloc;
        }
        let directs = self.directs(id);
        let poids_des_fichiers = match mesure {
            Mesure::Taille => directs.taille,
            Mesure::Place => directs.place,
        };
        // None : les fichiers posés directement dans le dossier.
        let mut candidats: Vec<(u64, Option<Id>)> = self
            .enfants(id)
            .map(|e| (self.poids(e, mesure), Some(e)))
            .chain([(poids_des_fichiers, None)])
            .filter(|(poids, _)| *poids > 0)
            .collect();
        candidats.sort_by_key(|(poids, _)| std::cmp::Reverse(*poids));
        let petit = |id: Id, genre: GenreDeLigne, poids: u64| Bloc {
            id,
            genre,
            nom: String::new(),
            poids,
            fichiers: 0,
            nombre: 0,
            ouvrable: false,
            enfants: Vec::new(),
        };
        let mut reste = petit(id, GenreDeLigne::Reste, 0);
        for (rang, (poids, enfant)) in candidats.into_iter().enumerate() {
            if rang >= BLOCS_PAR_DOSSIER || poids < minimum {
                reste.poids = reste.poids.saturating_add(poids);
                reste.nombre = reste.nombre.saturating_add(1);
            } else if let Some(e) = enfant {
                bloc.enfants.push(self.bloc(e, mesure, profondeur - 1, minimum));
            } else {
                bloc.enfants.push(Bloc {
                    fichiers: directs.fichiers,
                    ..petit(id, GenreDeLigne::Fichiers, poids)
                });
            }
        }
        if reste.nombre > 0 {
            bloc.enfants.push(reste);
        }
        bloc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arbre::{Directs, Noms, RACINE};

    fn directs(taille: u64) -> Directs {
        Directs {
            taille,
            place: 1,
            fichiers: 1,
            ..Directs::default()
        }
    }

    fn noms(nombre: usize) -> Noms {
        let mut noms = Noms::default();
        for i in 0..nombre {
            noms.ajouter(&format!("d{i}").encode_utf16().collect::<Vec<_>>());
        }
        noms
    }

    #[test]
    fn les_blocs_vont_du_plus_lourd_au_plus_leger_et_les_petits_se_reunissent() {
        let mut a = Arbre::nouveau(&[65], false);
        a.remplir(RACINE, directs(5000), &noms(4));
        for (id, taille) in [(1, 10_000), (2, 3), (3, 2), (4, 0)] {
            a.remplir(id, directs(taille), &Noms::default());
        }
        a.totaliser(false);
        let carte = a.carte(RACINE, Mesure::Taille).unwrap();
        assert_eq!(carte.poids, 15_005);
        let vus: Vec<_> = carte
            .enfants
            .iter()
            .map(|b| (b.genre, b.id, b.poids, b.nombre))
            .collect();
        assert_eq!(
            vus,
            [
                (GenreDeLigne::Dossier, 1, 10_000, 0),
                (GenreDeLigne::Fichiers, 0, 5000, 0),
                (GenreDeLigne::Reste, 0, 5, 2),
            ]
        );
        let somme: u64 = carte.enfants.iter().map(|b| b.poids).sum();
        assert_eq!(somme, carte.poids, "rien ne manque sur la carte");
        assert!(a.carte(99, Mesure::Taille).is_none());
    }

    #[test]
    fn la_carte_reste_petite_sur_un_dossier_immense() {
        let mut a = Arbre::nouveau(&[65], false);
        let premiers = a.remplir(RACINE, Directs::default(), &noms(200));
        for e in premiers {
            a.remplir(e, directs(100), &Noms::default());
        }
        a.totaliser(false);
        let carte = a.carte(RACINE, Mesure::Taille).unwrap();
        assert_eq!(carte.enfants.len(), BLOCS_PAR_DOSSIER + 1);
        assert_eq!(carte.enfants.last().unwrap().nombre, 140);
    }

    #[test]
    fn au_dela_de_quatre_niveaux_le_contenu_ne_se_detaille_plus() {
        let mut a = Arbre::nouveau(&[65], false);
        let mut id = RACINE;
        for _ in 0..8 {
            id = a.remplir(id, directs(10), &noms(1)).start;
        }
        a.totaliser(false);
        let mut bloc = &a.carte(RACINE, Mesure::Taille).unwrap();
        let mut niveaux = 0;
        while let Some(b) = bloc.enfants.iter().find(|b| b.genre == GenreDeLigne::Dossier) {
            bloc = b;
            niveaux += 1;
        }
        assert_eq!(niveaux, PROFONDEUR);
        assert!(bloc.ouvrable, "on peut encore y entrer");
    }
}
