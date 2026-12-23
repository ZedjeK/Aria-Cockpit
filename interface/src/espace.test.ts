import { describe, expect, it } from 'vitest';
import type { LigneEspace } from './api';
import { TACHE_ANALYSE, analyseEnCours, aplatir, mesureDe, triSuivant } from './espace';

function ligne(genre: LigneEspace['genre'], id: number, nom: string, taille: number): LigneEspace {
  return {
    genre,
    id,
    nom,
    taille,
    place: taille * 2,
    fichiers: 1,
    dossiers: 0,
    illisibles: 0,
    liens: 0,
    modifie: 0,
    ouvrable: genre === 'dossier' || genre === 'fichiers',
    nombre: 0,
  };
}

const racine = ligne('dossier', 0, 'C:\\', 100);
const contenus = new Map([
  ['d0', [ligne('dossier', 1, 'Jeux', 75), ligne('fichiers', 0, '', 25)]],
  ['f0', [ligne('fichier', 0, 'a?', 20), ligne('fichier', 0, 'a?', 5)]],
]);

describe('analyseEnCours', () => {
  const tache = (id: number, libelle: string, etape: 'en-cours' | 'annulee') => ({
    id,
    libelle,
    progression: null,
    detail: '',
    etape,
  });

  it('trouve l’analyse qui tourne parmi les autres tâches', () => {
    const taches = {
      1: tache(1, 'Mise à jour', 'en-cours'),
      2: tache(2, TACHE_ANALYSE, 'annulee'),
      3: tache(3, TACHE_ANALYSE, 'en-cours'),
    };
    expect(analyseEnCours(taches)?.id).toBe(3);
  });

  it('ne rend rien quand la dernière analyse est finie', () => {
    expect(analyseEnCours({ 2: tache(2, TACHE_ANALYSE, 'annulee') })).toBeUndefined();
  });
});

describe('aplatir', () => {
  it('ne montre que la racine tant que rien n’est ouvert', () => {
    expect(aplatir(racine, contenus, new Set(), 'taille').map((r) => r.cle)).toEqual(['d0']);
  });

  it('range chaque contenu sous sa ligne, avec sa profondeur et sa part', () => {
    const rangees = aplatir(racine, contenus, new Set(['d0']), 'taille');
    expect(rangees.map((r) => [r.cle, r.niveau, r.part])).toEqual([
      ['d0', 0, 1],
      ['d1', 1, 0.75],
      ['f0', 1, 0.25],
    ]);
  });

  it('garde une clé unique pour deux noms écrits pareil', () => {
    const cles = aplatir(racine, contenus, new Set(['d0', 'f0']), 'place').map((r) => r.cle);
    expect(cles).toHaveLength(5);
    expect(new Set(cles).size).toBe(5);
  });

  it('montre ouverte une ligne dont le contenu n’est pas encore arrivé', () => {
    const rangees = aplatir(racine, contenus, new Set(['d0', 'd1']), 'taille');
    expect(rangees.find((r) => r.cle === 'd1')?.ouverte).toBe(true);
    expect(rangees).toHaveLength(3);
  });

  it('ne divise pas par un dossier vide', () => {
    expect(aplatir(ligne('dossier', 0, 'vide', 0), new Map(), new Set(), 'taille')[0]?.part).toBe(0);
  });
});

describe('tri', () => {
  it('renverse la même colonne et repart de l’ordre naturel sur une autre', () => {
    const taille = { colonne: 'taille', inverse: false } as const;
    expect(triSuivant(taille, 'taille')).toEqual({ colonne: 'taille', inverse: true });
    expect(triSuivant({ colonne: 'taille', inverse: true }, 'nom')).toEqual({ colonne: 'nom', inverse: false });
  });

  it('mesure la place seulement sur la colonne du disque', () => {
    expect(mesureDe({ colonne: 'place', inverse: false })).toBe('place');
    expect(mesureDe({ colonne: 'nom', inverse: false })).toBe('taille');
  });
});