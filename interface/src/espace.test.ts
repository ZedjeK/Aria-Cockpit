import { describe, expect, it } from 'vitest';
import type { BilanMenage, BlocEspace, CopieEspace, GroupeEspace, LigneEspace, TrouvailleEspace } from './api';
import {
  AUCUNE_RECHERCHE,
  AUCUN_FILTRE,
  TACHE_ANALYSE,
  aOuvrirPour,
  aplatir,
  cheminLisible,
  choisiSous,
  choixDe,
  cocheDeLaRangee,
  cocheDeLaTrouvaille,
  copiesGardees,
  dernierPresent,
  estParti,
  estSurLaCarte,
  groupesParCle,
  lireLaRecherche,
  lireLaSaisie,
  memeChoix,
  mesureDe,
  pourcentage,
  preselectionner,
  recolteRestante,
  resumeDesFiltres,
  tacheEnCours,
  totalDesCoches,
  triSuivant,
  trierLesTrouvailles,
  type SaisieRecherche,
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
    debut: 0,
    annulable: true,
    lectureSeule: true,
    enGrand: true,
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

describe('trierLesTrouvailles', () => {
  const gros = (nom: string, taille: number, chemin: string): TrouvailleEspace => ({
    genre: 'fichier',
    dossier: 1,
    chemin,
    nom,
    taille,
    place: 100 - taille,
    modifie: taille,
  });
  const liste = [gros('b10', 5, 'C:\\x'), gros('b9', 9, 'C:\\a'), gros('É', 1, 'C:\\m')];
  const noms = (colonne: Parameters<typeof trierLesTrouvailles>[1]['colonne'], inverse = false): string[] =>
    trierLesTrouvailles(liste, { colonne, inverse }).map((f) => f.nom);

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

describe('la recherche', () => {
  const lue = (saisie: Partial<SaisieRecherche>, connues: string[] = []) =>
    lireLaRecherche({ ...AUCUNE_RECHERCHE, ...saisie }, connues);

  it('sans rien de saisi, ne restreint rien', () => {
    expect(lue({})).toEqual({
      nom: '',
      expression: false,
      quoi: 'fichiers',
      tailleMin: 0,
      tailleMax: 0,
      modifieMin: 0,
      modifieMax: 0,
      familles: [],
    });
  });

  it('compte les tailles en octets, sans jamais sortir de ce que Rust sait lire', () => {
    expect(lue({ min: 1.5, uniteMin: 1024, max: 2 })).toMatchObject({ tailleMin: 1536, tailleMax: 2 * 1024 * 1024 });
    expect(lue({ min: -3, max: undefined })).toMatchObject({ tailleMin: 0, tailleMax: 0 });
    expect(lue({ max: 1e300 }).tailleMax).toBe(Number.MAX_SAFE_INTEGER);
  });

  it('compte les deux jours en entier, à l’heure d’ici', () => {
    const { modifieMin, modifieMax } = lue({ depuis: '2026-03-28', jusqua: '2026-03-29' });
    expect(modifieMin).toBe(new Date(2026, 2, 28).getTime() / 1000);
    expect(modifieMax).toBe(new Date(2026, 2, 30).getTime() / 1000 - 1);
    expect(lue({ depuis: 'demain' }).modifieMin).toBe(0);
  });

  it('n’envoie que des types que la page montre', () => {
    const familles = ['Vidéos', 'Images'];
    expect(lue({ familles }, ['Images']).familles).toEqual(['Images']);
    expect(lue({ familles, quoi: 'tout' }, familles).familles).toEqual([]);
  });

  it('dit quelle ligne garder pour que l’élément choisi se voie', () => {
    const fil = [
      { id: 0, nom: 'C:\\' },
      { id: 4, nom: 'a' },
      { id: 9, nom: 'b' },
    ];
    const choix = { genre: 'fichier', id: 9, nom: 'x.txt' } as const;
    expect(choisiSous('d0', choix, fil).dossier).toBe(4);
    expect(choisiSous('d9', choix, fil)).toEqual({ dossier: null, fichier: null });
    expect(choisiSous('d7', choix, fil).dossier).toBeNull();
    expect(choisiSous('f9', choix, fil).fichier).toBe('x.txt');
    expect(choisiSous('f4', choix, fil).fichier).toBeNull();
    expect(choisiSous('f9', null, []).fichier).toBeNull();
  });
});

describe('ce qui se coche pour la corbeille', () => {
  const pc = ligne('dossier', 0, 'Ce PC', 100);
  const lignes = aplatir(
    pc,
    new Map([
      ['d0', [ligne('dossier', 1, 'C:\\', 100)]],
      ['d1', [ligne('dossier', 2, 'Jeux', 75), ligne('fichiers', 1, '', 20), ligne('reste', 1, '', 5)]],
      ['d2', [ligne('dossier', 3, 'vieux', 70)]],
      ['f1', [ligne('fichier', 1, 'a.iso', 20)]],
    ]),
    new Set(['d0', 'd1', 'd2', 'f1']),
    'taille',
  );
  const coches = lignes.map(cocheDeLaRangee).filter((c) => c !== null);
  const trouvaille = (genre: 'dossier' | 'fichier', dossier: number, chemin: string, nom: string, taille = 1): TrouvailleEspace => ({
    genre,
    dossier,
    chemin,
    nom,
    taille,
    place: taille * 2,
    modifie: 0,
  });
  const parti = (genre: 'dossier' | 'fichier', chemin: string): BilanMenage['partis'][number] => ({
    genre,
    dossier: 0,
    nom: '',
    chemin,
    perdu: false,
  });

  it('un dossier ou un fichier, jamais la racine, un disque ou des éléments réunis', () => {
    expect(lignes.map((r) => r.chemin)).toEqual(['', 'C:\\', 'C:\\Jeux', 'C:\\Jeux\\vieux', '', 'C:\\a.iso', '']);
    expect(coches.map((c) => [c.cible, c.chemin])).toEqual([
      [{ genre: 'dossier', id: 2 }, 'C:\\Jeux'],
      [{ genre: 'dossier', id: 3 }, 'C:\\Jeux\\vieux'],
      [{ genre: 'fichier', id: 1, nom: 'a.iso' }, 'C:\\a.iso'],
    ]);
    // Un dossier analysé seul ne part pas non plus : c'est la racine.
    expect(aplatir(ligne('dossier', 0, 'D:\\Films', 1), new Map(), new Set(), 'taille').map(cocheDeLaRangee)).toEqual([null]);
    expect(cocheDeLaTrouvaille(trouvaille('dossier', 1, '', 'C:\\'))).toBeNull();
    expect(cocheDeLaTrouvaille(trouvaille('dossier', 0, 'D:\\', 'Films'))).toBeNull();
  });

  it('porte la même clé dans le tableau et dans les listes', () => {
    expect(cocheDeLaTrouvaille(trouvaille('fichier', 1, 'C:\\', 'a.iso'))?.cle).toBe(coches[2]?.cle);
    expect(cocheDeLaTrouvaille(trouvaille('dossier', 2, 'C:\\', 'Jeux'))?.cle).toBe(coches[0]?.cle);
  });

  it('ne pèse pas deux fois ce qui est déjà dans un dossier coché', () => {
    expect(totalDesCoches(coches, 'taille')).toEqual({ nombre: 2, poids: 95 });
    expect(totalDesCoches(coches.slice(1), 'place')).toEqual({ nombre: 2, poids: 180 });
    expect(totalDesCoches([], 'taille')).toEqual({ nombre: 0, poids: 0 });
  });

  it('reconnaît ce qui est parti, avec son contenu et rien de plus', () => {
    const est = estParti([parti('dossier', 'C:\\Jeux'), parti('fichier', 'C:\\a.iso')]);
    for (const chemin of ['C:\\Jeux', 'C:\\Jeux\\vieux\\b', 'C:\\a.iso']) expect(est(chemin)).toBe(true);
    for (const chemin of ['', 'C:\\', 'C:\\Jeux 2', 'C:\\a.iso.bak', 'D:\\Jeux']) expect(est(chemin)).toBe(false);
  });

  it('laisse la carte sur le dernier dossier encore là', () => {
    const fil = [
      { id: 0, nom: 'Ce PC' },
      { id: 1, nom: 'C:\\' },
      { id: 2, nom: 'Jeux' },
      { id: 3, nom: 'vieux' },
    ];
    expect(dernierPresent(fil, estParti([parti('dossier', 'C:\\Jeux')]))?.id).toBe(1);
    expect(dernierPresent(fil, estParti([]))?.id).toBe(3);
  });

  it('retire des résultats ce qui est parti, sans soustraire deux fois', () => {
    const recolte = {
      trouves: [
        trouvaille('dossier', 2, 'C:\\', 'Jeux', 75),
        trouvaille('fichier', 2, 'C:\\Jeux', 'j.exe', 5),
        trouvaille('fichier', 1, 'C:\\', 'a.iso', 20),
      ],
      nombre: 12,
      taille: 100,
      place: 200,
      illisibles: 0,
      arretee: false,
    };
    const reste = recolteRestante(recolte, estParti([parti('dossier', 'C:\\Jeux')]));
    expect(reste.trouves.map((t) => t.nom)).toEqual(['a.iso']);
    expect([reste.nombre, reste.taille, reste.place]).toEqual([10, 25, 50]);
    expect(recolteRestante(recolte, estParti([]))).toBe(recolte);
  });
});

describe('les doublons', () => {
  const copie = (dossier: number, nom: string, protegee: string | null = null): CopieEspace => ({
    genre: 'fichier',
    dossier,
    chemin: `D:\\${dossier}`,
    nom,
    taille: 10,
    place: 10,
    modifie: 0,
    protegee,
  });
  const groupe = (empreinte: string, copies: CopieEspace[], nombre = copies.length): GroupeEspace => ({
    empreinte,
    poids: 10,
    taille: 10,
    place: 10,
    nombre,
    copies,
  });
  const photos = groupe('aa', [copie(1, 'a'), copie(2, 'b'), copie(2, 'c')]);
  const dll = groupe('bb', [copie(9, 'x.dll', 'c’est un dossier de Windows'), copie(1, 'x.dll')]);
  const cles = (m: ReadonlyMap<string, unknown>): string[] => [...m.keys()].sort();

  it('garde la plus ancienne ou la plus récente, et coche les autres', () => {
    expect(cles(preselectionner([photos], new Map(), 'ancienne'))).toEqual(['f2/b', 'f2/c']);
    const ancienne = preselectionner([photos], new Map(), 'ancienne');
    // Une autre présélection remplace la première : la copie gardée se décoche.
    expect(cles(preselectionner([photos], ancienne, 'recente'))).toEqual(['f1/a', 'f2/b']);
  });

  it('garde toutes les copies d’un dossier, et laisse les groupes qui n’y sont pas', () => {
    expect(cles(preselectionner([photos, dll], new Map(), { dossier: 2 }))).toEqual(['f1/a']);
  });

  it('ne coche jamais une copie protégée', () => {
    expect(cles(preselectionner([dll], new Map(), 'recente'))).toEqual([]);
    expect(cles(preselectionner([dll], new Map(), 'ancienne'))).toEqual(['f1/x.dll']);
    expect(cles(groupesParCle([photos, dll]))).toEqual(['f1/a', 'f1/x.dll', 'f2/b', 'f2/c']);
  });

  it('compte ce qui resterait, copies non montrées comprises', () => {
    const coches = preselectionner([photos], new Map(), 'ancienne');
    expect(copiesGardees(photos, coches)).toBe(1);
    expect(copiesGardees({ ...photos, nombre: 5 }, coches)).toBe(3);
  });
});
