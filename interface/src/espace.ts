// L'espace disque, sans rien d'affiché : de quoi ranger en une seule liste les dossiers ouverts de l'analyse.
import type { Avancement } from 'aria-interface';
import type { BlocEspace, EtapeEspace, FiltresEspace, GrosFichier, LigneEspace, TriEspace } from './api';

/** Le nom que Rust donne à la tâche (`TACHE`, dans espace.rs) : l'avancement ne porte pas d'autre repère. */
export const TACHE_ANALYSE = "Analyse de l'espace disque";

/** De même pour la relecture d'un seul dossier (`TACHE_TYPES`, dans espace.rs). */
export const TACHE_TYPES = "Types et âge d'un dossier";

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

export function memeChoix(a: Choix | null, b: Choix | null): boolean {
  return a !== null && b !== null && a.genre === b.genre && a.id === b.id && a.nom === b.nom;
}

/** Les lignes du tableau à ouvrir pour que l'élément choisi se voie. */
export function aOuvrirPour(choix: Choix, fil: readonly EtapeEspace[]): string[] {
  const dossiers = fil.map((e) => `d${e.id}`);
  if (choix.genre === 'dossier') return dossiers.slice(0, -1);
  return choix.genre === 'fichier' ? [...dossiers, `f${choix.id}`] : dossiers;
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
  return [...noms.map((e) => e.nom), ...(fichier ? [fichier] : [])].reduce(
    (chemin, nom) => (chemin === '' || chemin.endsWith('\\') ? chemin + nom : `${chemin}\\${nom}`),
    '',
  );
}

export type ColonneGros = 'nom' | 'taille' | 'place' | 'modifie' | 'chemin';

const parNom = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });

/** Les plus gros fichiers dans l'ordre voulu : du plus grand au plus petit, ou de A à Z ; `inverse` renverse. */
export function trierLesGros(
  fichiers: readonly GrosFichier[],
  tri: { colonne: ColonneGros; inverse: boolean },
): GrosFichier[] {
  const { colonne } = tri;
  const ordre = (a: GrosFichier, b: GrosFichier): number =>
    colonne === 'nom' || colonne === 'chemin' ? parNom.compare(a[colonne], b[colonne]) : b[colonne] - a[colonne];
  return [...fichiers].sort((a, b) => (tri.inverse ? -ordre(a, b) : ordre(a, b)));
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

/** Une ligne du tableau, à sa profondeur. */
export interface Rangee {
  /** Unique dans le tableau. */
  readonly cle: string;
  readonly ligne: LigneEspace;
  readonly niveau: number;
  /** Sa part de la ligne qui la contient, entre 0 et 1. */
  readonly part: number;
  readonly ouverte: boolean;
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

  function poser(ligne: LigneEspace, niveau: number, total: number, parent: string): void {
    const contenu = cleDuContenu(ligne);
    let cle = ligne.genre === 'fichier' || ligne.genre === 'reste' ? `${parent}/${ligne.genre}/${ligne.nom}` : contenu;
    // Deux noms que l'écran écrit pareil restent deux lignes.
    while (vues.has(cle)) cle += '+';
    vues.add(cle);
    const ouverte = ligne.ouvrable && ouvertes.has(contenu);
    rangees.push({ cle, ligne, niveau, part: total > 0 ? Math.min(1, ligne[mesure] / total) : 0, ouverte });
    if (!ouverte) return;
    for (const enfant of contenus.get(contenu) ?? []) poser(enfant, niveau + 1, ligne[mesure], contenu);
  }

  poser(racine, 0, racine[mesure], '');
  return rangees;
}