import { describe, expect, it } from 'vitest';
import type { BlocEspace, GrosFichier, LigneEspace } from './api';
import {
  AUCUN_FILTRE,
  TACHE_ANALYSE,
  aOuvrirPour,
  aplatir,
  cheminLisible,
  choixDe,
  estSurLaCarte,
  lireLaSaisie,
  memeChoix,
  mesureDe,
  pourcentage,
  resumeDesFiltres,
  tacheEnCours,
  triSuivant,
  trierLesGros,
} from './espace';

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

describe('tacheEnCours', () => {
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
    expect(tacheEnCours(taches, TACHE_ANALYSE)?.id).toBe(3);
  });

  it('ne rend rien quand la dernière analyse est finie', () => {
    expect(tacheEnCours({ 2: tache(2, TACHE_ANALYSE, 'annulee') }, TACHE_ANALYSE)).toBeUndefined();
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

describe('l’élément choisi', () => {
  const fil = [
    { id: 0, nom: 'Ce PC' },
    { id: 1, nom: 'C:\\' },
    { id: 9, nom: 'Jeux' },
  ];

  it('ouvre ce qui le contient, et rien de plus', () => {
    expect(aOuvrirPour({ genre: 'dossier', id: 9, nom: '' }, fil)).toEqual(['d0', 'd1']);
    expect(aOuvrirPour({ genre: 'fichiers', id: 9, nom: '' }, fil)).toEqual(['d0', 'd1', 'd9']);
    expect(aOuvrirPour({ genre: 'fichier', id: 9, nom: 'a.pak' }, fil)).toEqual(['d0', 'd1', 'd9', 'f9']);
  });

  it('a un chemin lisible, sans « Ce PC »', () => {
    expect(cheminLisible(fil, 'a.pak')).toBe('C:\\Jeux\\a.pak');
    expect(cheminLisible(fil.slice(0, 1))).toBe('Ce PC');
    expect(cheminLisible([])).toBe('');
  });

  it('est le même d’une vue à l’autre', () => {
    const duTableau = choixDe(ligne('dossier', 9, 'Jeux', 1));
    expect(memeChoix(duTableau, choixDe({ genre: 'dossier', id: 9, nom: 'autre écriture' }))).toBe(true);
    expect(memeChoix(duTableau, choixDe({ genre: 'fichiers', id: 9, nom: '' }))).toBe(false);
    expect(choixDe(ligne('reste', 9, '', 1))).toBeNull();
    expect(memeChoix(null, null)).toBe(false);
  });

  it('se cherche à tous les niveaux de la carte', () => {
    const bloc = (genre: BlocEspace['genre'], id: number, enfants: BlocEspace[] = []): BlocEspace => ({
      genre,
      id,
      nom: '',
      poids: 1,
      fichiers: 1,
      nombre: 0,
      ouvrable: true,
      enfants,
    });
    const carte = bloc('dossier', 0, [bloc('dossier', 1, [bloc('fichiers', 1)]), bloc('reste', 0)]);
    expect(estSurLaCarte(carte, { genre: 'fichier', id: 1, nom: 'a' })).toBe(true);
    expect(estSurLaCarte(carte, { genre: 'dossier', id: 1, nom: '' })).toBe(true);
    expect(estSurLaCarte(carte, { genre: 'fichiers', id: 0, nom: '' })).toBe(false);
  });
});

describe('trierLesGros', () => {
  const gros = (nom: string, taille: number, chemin: string): GrosFichier => ({
    dossier: 1,
    chemin,
    nom,
    taille,
    place: 100 - taille,
    modifie: taille,
  });
  const liste = [gros('b10', 5, 'C:\\x'), gros('b9', 9, 'C:\\a'), gros('É', 1, 'C:\\m')];
  const noms = (colonne: Parameters<typeof trierLesGros>[1]['colonne'], inverse = false): string[] =>
    trierLesGros(liste, { colonne, inverse }).map((f) => f.nom);

  it('va du plus gros au plus petit, et de A à Z', () => {
    expect(noms('taille')).toEqual(['b9', 'b10', 'É']);
    expect(noms('place')).toEqual(['É', 'b10', 'b9']);
    expect(noms('nom')).toEqual(['b9', 'b10', 'É']);
    expect(noms('nom', true)).toEqual(['É', 'b10', 'b9']);
    expect(noms('chemin')).toEqual(['b9', 'É', 'b10']);
    expect(liste[0]?.nom).toBe('b10');
  });
});

describe('pourcentage', () => {
  const lu = (part: number, total: number): string => pourcentage(part, total).replace(/\s/g, ' ');

  it('ne dit jamais zéro pour ce qui existe', () => {
    expect(lu(1, 4)).toBe('25 %');
    expect(lu(1, 1e6)).toBe('< 0,1 %');
    expect(lu(0, 10)).toBe('0 %');
    expect(lu(5, 0)).toBe('0 %');
  });
});

describe('les filtres', () => {
  it('se lisent comme ils se tapent', () => {
    const lus = lireLaSaisie({ ...AUCUN_FILTRE, exclure: ' node_modules, *.iso ;; ', expression: ' ^a ' });
    expect(lus).toEqual({ exclure: ['node_modules', '*.iso'], inclure: [], expression: '^a', tailleMin: 0, ageMinJours: 0 });
  });

  it('se résument en clair', () => {
    expect(resumeDesFiltres(lireLaSaisie(AUCUN_FILTRE))).toEqual([]);
    expect(
      resumeDesFiltres({ exclure: ['a'], inclure: ['*.mkv'], expression: 'x', tailleMin: 1048576, ageMinJours: 365 }),
    ).toEqual(['sans a', 'seulement *.mkv', 'nom qui contient /x/', 'au moins 1 Mo', 'pas modifiés depuis plus d’un an']);
  });
});
