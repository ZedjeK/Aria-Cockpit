// L'espace disque, sans rien d'affiché : de quoi ranger en une seule liste les dossiers ouverts de l'analyse.
import type { Avancement } from 'aria-interface';
import type {
  BilanMenage,
  BlocEspace,
  CibleMenage,
  CriteresEspace,
  EtapeEspace,
  FiltresEspace,
  GroupeEspace,
  LigneEspace,
  RecolteEspace,
  TriEspace,
  TrouvailleEspace,
} from './api';

/** Le nom que Rust donne à la tâche (`TACHE`, dans espace.rs) : l'avancement ne porte pas d'autre repère. */
export const TACHE_ANALYSE = "Analyse de l'espace disque";

/** De même pour la relecture d'un seul dossier (`TACHE_TYPES`, dans espace.rs). */
export const TACHE_TYPES = "Types et âge d'un dossier";

/** Et pour une recherche (`TACHE_RECHERCHE`, dans espace.rs). */
export const TACHE_RECHERCHE = "Recherche dans l'espace disque";

/** Et pour les doublons (`TACHE`, dans doublons.rs). */
export const TACHE_DOUBLONS = 'Recherche de doublons';

/** Et pour le ménage (`TACHE`, dans menage.rs). */
export const TACHE_MENAGE = 'Mise à la corbeille';

/** L'avancement d'une tâche en cours, retrouvée par son nom parmi toutes celles de l'appli. */
export function tacheEnCours(taches: Record<number, Avancement>, libelle: string): Avancement | undefined {
  return Object.values(taches).find((t) => t.libelle === libelle && t.etape === 'en-cours');
}

/** L'élément choisi, le même dans toutes les vues. */
export interface Choix {
  readonly genre: 'dossier' | 'fichiers' | 'fichier';
  /** Le dossier lui-même, ou celui qui contient les fichiers. */
  readonly id: number;
  /** Le nom d'un fichier seul ; vide ailleurs. */
  readonly nom: string;
}

/** Ce que choisit un clic sur un élément ; rien pour les petits éléments réunis. */
export function choixDe(e: { genre: LigneEspace['genre']; id: number; nom: string }): Choix | null {
  if (e.genre === 'reste') return null;
  return { genre: e.genre, id: e.id, nom: e.genre === 'fichier' ? e.nom : '' };
}

/** Ce que choisit un clic sur un des plus gros fichiers, ou sur un résultat de recherche. */
export function choixDeLaTrouvaille(t: TrouvailleEspace): Choix {
  return { genre: t.genre, id: t.dossier, nom: t.genre === 'fichier' ? t.nom : '' };
}

export function memeChoix(a: Choix | null, b: Choix | null): boolean {
  return a !== null && b !== null && a.genre === b.genre && a.id === b.id && a.nom === b.nom;
}

/** Les lignes du tableau à ouvrir pour que l'élément choisi se voie. */
export function aOuvrirPour(choix: Choix, fil: readonly EtapeEspace[]): string[] {
  const dossiers = fil.map((e) => `d${e.id}`);
  if (choix.genre === 'dossier') return dossiers.slice(0, -1);
  return choix.genre === 'fichier' ? [...dossiers, `f${choix.id}`] : dossiers;
}

/** Ce qui, parmi les lignes rangées sous cette clé, mène à l'élément choisi : un sous-dossier, ou un fichier. */
export function choisiSous(
  cle: string,
  choix: Choix | null,
  fil: readonly EtapeEspace[],
): { dossier: number | null; fichier: string | null } {
  const id = Number(cle.slice(1));
  if (cle.startsWith('f')) {
    return { dossier: null, fichier: choix?.genre === 'fichier' && choix.id === id ? choix.nom : null };
  }
  const rang = fil.findIndex((e) => e.id === id);
  return { dossier: rang < 0 ? null : (fil[rang + 1]?.id ?? null), fichier: null };
}

/** Ce bloc représente-t-il l'élément choisi ? Un fichier seul n'a pas de bloc : ceux de son dossier en tiennent lieu. */
export function representeLeChoix(bloc: BlocEspace, choix: Choix | null): boolean {
  if (choix === null || bloc.id !== choix.id) return false;
  return bloc.genre === (choix.genre === 'dossier' ? 'dossier' : 'fichiers');
}

/** L'élément choisi est-il sur cette carte, à un niveau ou un autre ? */
export function estSurLaCarte(racine: BlocEspace, choix: Choix): boolean {
  return representeLeChoix(racine, choix) || racine.enfants.some((e) => estSurLaCarte(e, choix));
}

/** Plusieurs disques réunis : ce n'est pas un dossier que l'Explorateur sait montrer. */
export const estCePc = (e: { id: number; nom: string }): boolean => e.id === 0 && e.nom === 'Ce PC';

/** Le chemin à lire, sans « Ce PC » devant un disque. */
export function cheminLisible(fil: readonly EtapeEspace[], fichier = ''): string {
  const [premier, ...reste] = fil;
  const noms = premier && estCePc(premier) && reste.length > 0 ? reste : fil;
  return [...noms.map((e) => e.nom), ...(fichier ? [fichier] : [])].reduce(dansLeDossier, '');
}

function dansLeDossier(dossier: string, nom: string): string {
  return dossier === '' || dossier.endsWith('\\') ? dossier + nom : `${dossier}\\${nom}`;
}

export type ColonneTrouvaille = 'nom' | 'taille' | 'place' | 'modifie' | 'chemin';

const parNom = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });

/** Les plus gros fichiers, ou des résultats, du plus grand au plus petit ou de A à Z ; `inverse` renverse. */
export function trierLesTrouvailles(
  trouvailles: readonly TrouvailleEspace[],
  tri: { colonne: ColonneTrouvaille; inverse: boolean },
): TrouvailleEspace[] {
  const { colonne } = tri;
  const ordre = (a: TrouvailleEspace, b: TrouvailleEspace): number =>
    colonne === 'nom' || colonne === 'chemin' ? parNom.compare(a[colonne], b[colonne]) : b[colonne] - a[colonne];
  return [...trouvailles].sort((a, b) => (tri.inverse ? -ordre(a, b) : ordre(a, b)));
}

const POURCENT = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 1 });

/** Une part en pourcentage ; une part qui existe ne s'écrit jamais « 0 % ». */
export function pourcentage(part: number, total: number): string {
  if (total <= 0 || part <= 0) return POURCENT.format(0);
  return part / total < 0.001 ? `< ${POURCENT.format(0.001)}` : POURCENT.format(part / total);
}

/** Les filtres tels qu'ils se saisissent. */
export interface SaisieFiltres {
  exclure: string;
  inclure: string;
  expression: string;
  tailleMin: number;
  ageMinJours: number;
}

export const AUCUN_FILTRE: Readonly<SaisieFiltres> = {
  exclure: '',
  inclure: '',
  expression: '',
  tailleMin: 0,
  ageMinJours: 0,
};

const MO = 1024 * 1024;
export const TAILLES_MIN: readonly { valeur: number; titre: string }[] = [
  { valeur: 0, titre: 'Toutes les tailles' },
  { valeur: MO, titre: 'Au moins 1 Mo' },
  { valeur: 10 * MO, titre: 'Au moins 10 Mo' },
  { valeur: 100 * MO, titre: 'Au moins 100 Mo' },
  { valeur: 1024 * MO, titre: 'Au moins 1 Go' },
];

export const AGES_MIN: readonly { valeur: number; titre: string }[] = [
  { valeur: 0, titre: 'Toutes les dates' },
  { valeur: 30, titre: 'Plus d’un mois' },
  { valeur: 182, titre: 'Plus de 6 mois' },
  { valeur: 365, titre: 'Plus d’un an' },
  { valeur: 730, titre: 'Plus de 2 ans' },
  { valeur: 1826, titre: 'Plus de 5 ans' },
];

/** « node_modules, *.iso ; *.tmp » : trois noms. */
const decouper = (texte: string): string[] =>
  texte
    .split(/[,;\n]/)
    .map((m) => m.trim())
    .filter((m) => m !== '');

export function lireLaSaisie(saisie: Readonly<SaisieFiltres>): FiltresEspace {
  return {
    exclure: decouper(saisie.exclure),
    inclure: decouper(saisie.inclure),
    expression: saisie.expression.trim(),
    tailleMin: saisie.tailleMin,
    ageMinJours: saisie.ageMinJours,
  };
}

/** Ce que des filtres laissent de côté, une phrase courte par filtre ; rien s'il n'y en a aucun. */
export function resumeDesFiltres(f: FiltresEspace): string[] {
  const titre = (choix: readonly { valeur: number; titre: string }[], valeur: number, sinon: string): string =>
    (choix.find((c) => c.valeur === valeur)?.titre ?? sinon).toLowerCase().replace(/([mg])o$/, (o) => o.charAt(0).toUpperCase() + 'o');
  return [
    ...(f.exclure.length > 0 ? [`sans ${f.exclure.join(', ')}`] : []),
    ...(f.inclure.length > 0 ? [`seulement ${f.inclure.join(', ')}`] : []),
    ...(f.expression !== '' ? [`nom qui contient /${f.expression}/`] : []),
    ...(f.tailleMin > 0 ? [titre(TAILLES_MIN, f.tailleMin, `au moins ${f.tailleMin} octets`)] : []),
    ...(f.ageMinJours > 0 ? [`pas modifiés depuis ${titre(AGES_MIN, f.ageMinJours, `plus de ${f.ageMinJours} jours`)}`] : []),
  ];
}

export const UNITES: readonly { nom: string; octets: number }[] = [
  { nom: 'Ko', octets: 1024 },
  { nom: 'Mo', octets: MO },
  { nom: 'Go', octets: 1024 * MO },
];

/** Une recherche telle qu'elle se saisit. Un nombre effacé vaut `null` ou `undefined`, une date effacée ''. */
export interface SaisieRecherche {
  nom: string;
  expression: boolean;
  quoi: CriteresEspace['quoi'];
  min: number | null | undefined;
  uniteMin: number;
  max: number | null | undefined;
  uniteMax: number;
  /** Des jours, « 2026-12-23 », bornes comprises. */
  depuis: string;
  jusqua: string;
  familles: readonly string[];
}

export const AUCUNE_RECHERCHE: Readonly<SaisieRecherche> = {
  nom: '',
  expression: false,
  quoi: 'fichiers',
  min: null,
  uniteMin: MO,
  max: null,
  uniteMax: MO,
  depuis: '',
  jusqua: '',
  familles: [],
};

export const enOctets = (nombre: number | null | undefined, unite: number): number =>
  Math.min(Number.MAX_SAFE_INTEGER, Math.max(0, Math.round((nombre ?? 0) * unite)));

/** Le début d'un jour d'ici, en secondes Unix, ou celui du jour d'après ; 0 sans date. */
function debutDuJour(jour: string, decalage: 0 | 1): number {
  const [annee, mois, date] = jour.split('-').map(Number);
  if (!annee || !mois || !date) return 0;
  return Math.max(0, Math.floor(new Date(annee, mois - 1, date + decalage).getTime() / 1000));
}

/** Les critères à envoyer. `connues` : les types que l'analyse contient, les seuls que la page montre. */
export function lireLaRecherche(s: Readonly<SaisieRecherche>, connues: readonly string[]): CriteresEspace {
  return {
    nom: s.nom.trim(),
    expression: s.expression,
    quoi: s.quoi,
    tailleMin: enOctets(s.min, s.uniteMin),
    tailleMax: enOctets(s.max, s.uniteMax),
    modifieMin: debutDuJour(s.depuis, 0),
    modifieMax: Math.max(0, debutDuJour(s.jusqua, 1) - 1),
    familles: s.quoi === 'fichiers' ? s.familles.filter((f) => connues.includes(f)) : [],
  };
}

/** Une ligne du tableau, à sa profondeur. */
export interface Rangee {
  /** Unique dans le tableau. */
  readonly cle: string;
  readonly ligne: LigneEspace;
  readonly niveau: number;
  /** Sa part de la ligne qui la contient, entre 0 et 1. */
  readonly part: number;
  readonly ouverte: boolean;
  /** Son chemin à lire ; vide pour « Ce PC » et pour des éléments réunis. */
  readonly chemin: string;
}

/** Ce que la ligne contient se range sous cette clé ; un dossier et ses fichiers réunis portent le même numéro. */
export function cleDuContenu(ligne: LigneEspace): string {
  return `${ligne.genre === 'dossier' ? 'd' : 'f'}${ligne.id}`;
}

/** La colonne « Sur le disque » mesure la place occupée ; toutes les autres, la taille réelle. */
export function mesureDe(tri: TriEspace): 'taille' | 'place' {
  return tri.colonne === 'place' ? 'place' : 'taille';
}

/** Le tri après un clic sur une colonne : une nouvelle repart dans son ordre naturel, la même se renverse. */
export function triSuivant(tri: TriEspace, colonne: TriEspace['colonne']): TriEspace {
  return { colonne, inverse: tri.colonne === colonne && !tri.inverse };
}

/** Le tableau à montrer : la racine, puis ce que contient chaque ligne ouverte, dans l'ordre reçu. */
export function aplatir(
  racine: LigneEspace,
  contenus: ReadonlyMap<string, readonly LigneEspace[]>,
  ouvertes: ReadonlySet<string>,
  mesure: 'taille' | 'place',
): Rangee[] {
  const rangees: Rangee[] = [];
  const vues = new Set<string>();

  function poser(ligne: LigneEspace, niveau: number, total: number, parent: string, dossier: string): void {
    const contenu = cleDuContenu(ligne);
    let cle = ligne.genre === 'fichier' || ligne.genre === 'reste' ? `${parent}/${ligne.genre}/${ligne.nom}` : contenu;
    // Deux noms que l'écran écrit pareil restent deux lignes.
    while (vues.has(cle)) cle += '+';
    vues.add(cle);
    const ouverte = ligne.ouvrable && ouvertes.has(contenu);
    const seul = ligne.genre === 'dossier' || ligne.genre === 'fichier';
    const chemin = seul && !estCePc(ligne) ? dansLeDossier(dossier, ligne.nom) : '';
    rangees.push({ cle, ligne, niveau, part: total > 0 ? Math.min(1, ligne[mesure] / total) : 0, ouverte, chemin });
    if (!ouverte) return;
    // Les fichiers réunis sont dans le même dossier que leur ligne.
    const dessous = ligne.genre === 'fichiers' ? dossier : chemin;
    for (const enfant of contenus.get(contenu) ?? []) poser(enfant, niveau + 1, ligne[mesure], contenu, dessous);
  }

  poser(racine, 0, racine[mesure], '', '');
  return rangees;
}

/** Un élément coché pour la corbeille, dans n'importe quelle vue. */
export interface Coche {
  /** Unique dans l'analyse, la même dans toutes les vues. */
  readonly cle: string;
  readonly cible: CibleMenage;
  readonly chemin: string;
  readonly taille: number;
  readonly place: number;
}

const cleDeLaCible = (c: CibleMenage): string => (c.genre === 'dossier' ? `d${c.id}` : `f${c.id}/${c.nom}`);

/** Un disque entier ne va pas à la corbeille. */
const estUnDisque = (chemin: string): boolean => /^[a-z]:\\?$/i.test(chemin);

function cocheDe(cible: CibleMenage, chemin: string, poids: { taille: number; place: number }): Coche {
  return { cle: cleDeLaCible(cible), cible, chemin, taille: poids.taille, place: poids.place };
}

/** Ce que coche une ligne du tableau ; rien pour la racine, un disque ou des éléments réunis. */
export function cocheDeLaRangee({ ligne, niveau, chemin }: Rangee): Coche | null {
  if (niveau === 0 || chemin === '' || estUnDisque(chemin)) return null;
  if (ligne.genre === 'dossier') return cocheDe({ genre: 'dossier', id: ligne.id }, chemin, ligne);
  if (ligne.genre === 'fichier') return cocheDe({ genre: 'fichier', id: ligne.id, nom: ligne.nom }, chemin, ligne);
  return null;
}

const cheminDe = (t: TrouvailleEspace): string => dansLeDossier(t.chemin, t.nom);

/** Ce que coche un des plus gros fichiers, ou un résultat de recherche ; rien pour la racine ou un disque. */
export function cocheDeLaTrouvaille(t: TrouvailleEspace): Coche | null {
  const chemin = cheminDe(t);
  if (estUnDisque(chemin) || (t.genre === 'dossier' && t.dossier === 0)) return null;
  const cible: CibleMenage =
    t.genre === 'dossier' ? { genre: 'dossier', id: t.dossier } : { genre: 'fichier', id: t.dossier, nom: t.nom };
  return cocheDe(cible, chemin, t);
}

/** Ce chemin est-il dans un de ces dossiers ? Le dossier lui-même ne compte pas. */
export function dansUnDe(chemin: string, dossiers: ReadonlySet<string>): boolean {
  for (let fin = chemin.lastIndexOf('\\'); fin > 0; fin = chemin.lastIndexOf('\\', fin - 1)) {
    // « C:\ » garde sa barre, les autres dossiers n'en ont pas.
    if (dossiers.has(chemin.slice(0, fin)) || dossiers.has(chemin.slice(0, fin + 1))) return true;
  }
  return false;
}

/** Combien d'éléments partiraient, et leur poids : ce qui est déjà dans un dossier coché ne compte pas deux fois. */
export function totalDesCoches(
  coches: Iterable<Coche>,
  mesure: 'taille' | 'place',
): { nombre: number; poids: number } {
  const liste = [...coches];
  const dossiers = new Set(liste.filter((c) => c.cible.genre === 'dossier').map((c) => c.chemin));
  const seuls = liste.filter((c) => !dansUnDe(c.chemin, dossiers));
  return { nombre: seuls.length, poids: seuls.reduce((total, c) => total + c[mesure], 0) };
}

/** Ce qui est parti à la corbeille : de quoi reconnaître un élément, ou un dossier qui en faisait partie. */
export function estParti(partis: BilanMenage['partis']): (chemin: string) => boolean {
  const tous = new Set(partis.map((p) => p.chemin));
  const dossiers = new Set(partis.filter((p) => p.genre === 'dossier').map((p) => p.chemin));
  return (chemin) => tous.has(chemin) || dansUnDe(chemin, dossiers);
}

/** Les résultats d'une recherche, sans ce qui est parti. */
export function recolteRestante<R extends RecolteEspace>(recolte: R, parti: (chemin: string) => boolean): R {
  const sortis = recolte.trouves.filter((t) => parti(cheminDe(t)));
  if (sortis.length === 0) return recolte;
  const dossiers = new Set(sortis.filter((t) => t.genre === 'dossier').map(cheminDe));
  const seuls = sortis.filter((t) => !dansUnDe(cheminDe(t), dossiers));
  const moins = (total: number, mesure: 'taille' | 'place'): number =>
    Math.max(0, total - seuls.reduce((somme, t) => somme + t[mesure], 0));
  return {
    ...recolte,
    trouves: recolte.trouves.filter((t) => !parti(cheminDe(t))),
    nombre: recolte.nombre - sortis.length,
    taille: moins(recolte.taille, 'taille'),
    place: moins(recolte.place, 'place'),
  };
}

/** Le dossier le plus profond de ce fil qui est encore là. */
export function dernierPresent(fil: readonly EtapeEspace[], parti: (chemin: string) => boolean): EtapeEspace | undefined {
  return fil.findLast((_, i) => !parti(cheminLisible(fil.slice(0, i + 1))));
}

/** La clé de chaque copie qui peut partir, et le groupe dont elle fait partie. */
export function groupesParCle(groupes: readonly GroupeEspace[]): ReadonlyMap<string, GroupeEspace> {
  const parCle = new Map<string, GroupeEspace>();
  for (const g of groupes) {
    for (const c of g.copies) {
      const coche = cocheDeLaTrouvaille(c);
      if (coche && c.protegee === null) parCle.set(coche.cle, g);
    }
  }
  return parCle;
}

/** Combien de copies de ce groupe resteraient ; celles qui ne sont pas montrées restent aussi. */
export function copiesGardees(g: GroupeEspace, coches: ReadonlyMap<string, unknown>): number {
  const parties = g.copies.filter((c) => coches.has(cocheDeLaTrouvaille(c)?.cle ?? ''));
  return g.nombre - parties.length;
}

/** Ce qu'une présélection garde dans chaque groupe : la copie la plus ancienne, la plus récente, ou celles d'un dossier. */
export type Garder = 'ancienne' | 'recente' | { readonly dossier: number };

/**
 * Ce qui serait coché en ne gardant que ce que dit `garder`. Une copie protégée ne se coche jamais, et un groupe sans
 * copie à garder ne change pas.
 */
export function preselectionner(
  groupes: readonly GroupeEspace[],
  coches: ReadonlyMap<string, Coche>,
  garder: Garder,
): Map<string, Coche> {
  const voulues = new Map(coches);
  for (const { copies } of groupes) {
    const gardees =
      garder === 'ancienne'
        ? copies.slice(0, 1)
        : garder === 'recente'
          ? copies.slice(-1)
          : copies.filter((c) => c.dossier === garder.dossier);
    if (gardees.length === 0) continue;
    for (const c of copies) {
      const coche = cocheDeLaTrouvaille(c);
      if (!coche) continue;
      if (gardees.includes(c) || c.protegee !== null) voulues.delete(coche.cle);
      else voulues.set(coche.cle, coche);
    }
  }
  return voulues;
}
