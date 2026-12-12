// Les règles d'une courbe de ventilation, côté interface : elles servent à dire tout de suite ce qui ne va pas.
// Rust revérifie tout avant d'envoyer quoi que ce soit aux ventilateurs (reglages/src/ventilation/courbe.rs).
import type { PointCourbe } from './api';

export const POINTS_MIN = 2;
export const POINTS_MAX = 6;
export const TEMPERATURE_MIN = 20;
export const TEMPERATURE_MAX = 95;
/** Au-delà, plein régime quelle que soit la courbe. */
export const PLEIN_REGIME = 85;

/** Pourquoi la courbe est inutilisable, ou une chaîne vide si elle va. */
export function verifierCourbe(points: PointCourbe[]): string {
  if (points.length < POINTS_MIN || points.length > POINTS_MAX) {
    return `La courbe doit avoir de ${POINTS_MIN} à ${POINTS_MAX} points.`;
  }
  const entier = (n: unknown) => typeof n === 'number' && Number.isInteger(n);
  if (points.some((p) => !entier(p.temperature) || !entier(p.vitesse))) {
    return 'Chaque point a une température et une vitesse en nombres entiers.';
  }
  if (points.some((p) => p.temperature < TEMPERATURE_MIN || p.temperature > TEMPERATURE_MAX)) {
    return `Les températures vont de ${TEMPERATURE_MIN} à ${TEMPERATURE_MAX} °C.`;
  }
  if (points.some((p) => p.vitesse < 0 || p.vitesse > 100)) {
    return 'Les vitesses vont de 0 à 100 %.';
  }
  for (let i = 1; i < points.length; i++) {
    const avant = points[i - 1];
    const apres = points[i];
    if (avant === undefined || apres === undefined) continue;
    if (apres.temperature <= avant.temperature) return 'Chaque point doit être plus chaud que le précédent.';
    if (apres.vitesse < avant.vitesse) return 'La vitesse ne peut pas baisser quand la température monte.';
  }
  return '';
}

/** La vitesse qu'une courbe vaut à `t` °C, entre ses points (le palier au-delà du dernier). */
export function vitesseA(points: PointCourbe[], t: number): number {
  const premier = points[0];
  const dernier = points[points.length - 1];
  if (premier === undefined || dernier === undefined) return 100;
  if (t <= premier.temperature) return premier.vitesse;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    if (a === undefined || b === undefined) continue;
    if (t <= b.temperature) {
      const ecart = Math.max(1, b.temperature - a.temperature);
      return a.vitesse + Math.ceil(((b.vitesse - a.vitesse) * (t - a.temperature)) / ecart);
    }
  }
  return dernier.vitesse;
}

/** « 45 °C → 35 % · 60 °C → 50 % » */
export const resume = (points: PointCourbe[]): string =>
  points.map((p) => `${p.temperature} °C → ${p.vitesse} %`).join(' · ');

export const memesPoints = (a: PointCourbe[], b: PointCourbe[]): boolean =>
  a.length === b.length && a.every((p, i) => p.temperature === b[i]?.temperature && p.vitesse === b[i]?.vitesse);
