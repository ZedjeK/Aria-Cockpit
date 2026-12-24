import type { Avancement } from 'aria-interface';
import { describe, expect, it } from 'vitest';
import { ANNULABLES, assurance, dureeLisible, LECTURES, tacheAMontrer } from './en-cours';

const tache = (id: number, libelle: string, etape: Avancement['etape'] = 'en-cours'): Avancement => ({
  id,
  libelle,
  progression: null,
  detail: '',
  etape,
});
const liste = (...taches: Avancement[]) => Object.fromEntries(taches.map((t) => [t.id, t]));
const aucune: ReadonlySet<number> = new Set();

describe('l’opération montrée sur toute l’appli', () => {
  it('est la plus ancienne en cours', () => {
    const taches = liste(tache(3, 'Nettoyage'), tache(1, 'Analyse du PC', 'finie'), tache(2, 'Optimisation'));
    expect(tacheAMontrer(taches, aucune)?.id).toBe(2);
  });

  it('laisse celles qui sont en arrière-plan, et montre la suivante', () => {
    const taches = liste(tache(1, 'Analyse de l’espace disque'), tache(2, 'Nettoyage'));
    expect(tacheAMontrer(taches, new Set([1]))?.id).toBe(2);
    expect(tacheAMontrer(taches, new Set([1, 2]))).toBeUndefined();
  });

  it('laisse l’assistant GPU et la mise à jour d’Aria à leur propre écran', () => {
    expect(tacheAMontrer(liste(tache(1, 'Assistant GPU'), tache(2, 'Mise à jour 0.34.0')), aucune)).toBeUndefined();
    expect(tacheAMontrer(liste(tache(3, 'Mises à jour Windows')), aucune)?.id).toBe(3);
  });
});

describe('ce que l’écran dit', () => {
  it('ne promet la lecture seule que pour une lecture', () => {
    expect(assurance('Analyse du PC')).toContain('Lecture seule');
    expect(assurance('Nettoyage')).not.toContain('Lecture seule');
    expect(assurance('Une opération inconnue')).not.toContain('Lecture seule');
  });

  it('dit la durée en secondes, puis en minutes', () => {
    expect([-5, 0, 59_999, 60_000, 65_400].map(dureeLisible)).toEqual(['0 s', '0 s', '59 s', '1 min 00 s', '1 min 05 s']);
  });

  it('nomme les opérations comme le cœur', () => {
    const sources = import.meta.glob<string>('../../appli/src/*.rs', { query: '?raw', import: 'default', eager: true });
    const code = Object.values(sources).join('\n');
    expect(code).toContain('"Assistant GPU"');
    expect([...ANNULABLES, ...LECTURES].filter((nom) => !code.includes(`"${nom}"`))).toEqual([]);
  });
});
