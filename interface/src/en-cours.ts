// Ce que l'écran « en cours » dit d'une opération longue. Le cœur nomme ses opérations (événement « tache ») : les noms
// ci-dessous sont les siens, et un test les cherche dans son code.
import type { Avancement } from 'aria-interface';

/** L'assistant GPU a son propre écran. */
const ASSISTANT = 'Assistant GPU';
/** Le socle montre l'installation d'une version d'Aria Cockpit dans son dialogue. */
const VERSION_D_ARIA = /^Mise à jour \d/;

/** Les opérations qui s'arrêtent vraiment en route : ailleurs, un bouton « Annuler » mentirait. */
export const ANNULABLES: readonly string[] = [
  "Analyse de l'espace disque",
  "Types et âge d'un dossier",
  "Recherche dans l'espace disque",
  'Nettoyage',
  'Mises à jour Windows',
  "Mises à jour d'applications",
];

/** Les opérations qui ne font que lire. */
export const LECTURES: readonly string[] = [
  'Analyse du PC',
  'Lecture des réglages',
  'Analyse du nettoyage',
  'Vérification du pilote NVIDIA',
  'Recherche des mises à jour Windows',
  "Recherche des mises à jour d'applications",
  "Analyse de l'espace disque",
  "Types et âge d'un dossier",
  "Recherche dans l'espace disque",
];

/** L'opération à montrer sur toute l'appli : la plus ancienne en cours que la personne n'a pas mise en arrière-plan. */
export function tacheAMontrer(
  taches: Readonly<Record<number, Avancement>>,
  enArrierePlan: ReadonlySet<number>,
): Avancement | undefined {
  return Object.values(taches)
    .filter(
      (t) =>
        t.etape === 'en-cours' && !enArrierePlan.has(t.id) && t.libelle !== ASSISTANT && !VERSION_D_ARIA.test(t.libelle),
    )
    .sort((a, b) => a.id - b.id)[0];
}

/** Ce qui rassure pendant l'attente. */
export function assurance(libelle: string): string {
  return LECTURES.includes(libelle)
    ? 'Lecture seule : rien n’est modifié sur ton PC.'
    : 'Laisse Aria Cockpit ouvert jusqu’à la fin.';
}

/** « 12 s », puis « 1 min 05 s ». */
export function dureeLisible(ms: number): string {
  const secondes = Math.max(0, Math.floor(ms / 1000));
  if (secondes < 60) return `${secondes} s`;
  return `${Math.floor(secondes / 60)} min ${String(secondes % 60).padStart(2, '0')} s`;
}
