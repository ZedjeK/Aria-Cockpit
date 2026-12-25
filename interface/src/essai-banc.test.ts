import { describe, expect, it } from 'vitest';
import { presentation, tonDuVerdict } from './essai-banc';

describe('le test du banc d’essai', () => {
  it('ne montre en vert que ce qui a réussi', () => {
    expect(presentation('reussi').ton).toBe('succes');
    for (const autre of ['aSurveiller', 'arrete', 'carte', 'pilote', 'banc'] as const) {
      expect(presentation(autre).ton).not.toBe('succes');
    }
  });

  it('montre en erreur les trois causes de problème', () => {
    for (const cause of ['carte', 'pilote', 'banc'] as const) {
      expect(presentation(cause)).toEqual({ ton: 'erreur', genre: 'Problème trouvé' });
    }
  });

  it('un contrôle non testé n’est ni bon ni refusé', () => {
    expect(tonDuVerdict('reussi')).toBe('bon');
    expect(tonDuVerdict('nonTeste')).toBe('neutre');
    expect(tonDuVerdict('bancEnPanne')).toBe('refus');
  });
});
