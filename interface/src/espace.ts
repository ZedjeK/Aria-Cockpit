// L'espace disque, sans rien d'affiché : de quoi ranger en une seule liste les dossiers ouverts de l'analyse.
import type { LigneEspace, TriEspace } from './api';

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