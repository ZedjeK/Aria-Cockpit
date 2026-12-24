import type { Avancement } from 'aria-interface';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const taches = vi.hoisted((): Record<number, Avancement> => ({}));
vi.mock('aria-interface', () => ({ taches }));
vi.stubGlobal('document', { activeElement: null });

const { enCours } = await import('./en-cours.svelte');

let arreter: (() => void) | undefined;
let numero = 100;

/** Ce que font les effets de l'appli à chaque nouvelle du cœur ; l'attente d'avant est abandonnée. */
function dire(id: number, etape: Avancement['etape']): void {
  taches[id] = { id, libelle: 'Nettoyage', progression: null, detail: '', etape };
  enCours.noter();
  arreter?.();
  arreter = enCours.suivre();
}

describe('l’écran « en cours »', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    for (const id of Object.keys(taches)) delete taches[Number(id)];
    arreter?.();
    arreter = enCours.suivre();
    numero += 10;
  });

  it('ne montre pas une opération de moins d’une seconde', () => {
    dire(numero, 'en-cours');
    vi.advanceTimersByTime(900);
    dire(numero, 'finie');
    vi.advanceTimersByTime(5000);
    expect(enCours.tache).toBeUndefined();
  });

  it('paraît à une seconde, même si le cœur donne des nouvelles sans arrêt', () => {
    for (let i = 0; i < 10; i++) {
      dire(numero, 'en-cours');
      expect(enCours.tache).toBeUndefined();
      vi.advanceTimersByTime(100);
    }
    expect(enCours.tache?.id).toBe(numero);
  });

  it('se retire aussitôt sur un échec, jamais montré comme en cours', () => {
    dire(numero, 'en-cours');
    vi.advanceTimersByTime(1500);
    expect(enCours.tache?.id).toBe(numero);
    dire(numero, 'echec');
    expect(enCours.tache).toBeUndefined();
  });

  it('compte depuis le vrai départ de l’opération qui prend la suite', () => {
    dire(numero, 'en-cours');
    vi.advanceTimersByTime(2000);
    dire(numero + 1, 'en-cours');
    vi.advanceTimersByTime(3000);
    dire(numero, 'finie');
    expect(enCours.tache?.id).toBe(numero + 1);
    expect(Date.now() - enCours.debut(numero + 1)).toBe(3000);
  });

  it('ne revient pas pour une opération mise en arrière-plan', () => {
    dire(numero, 'en-cours');
    vi.advanceTimersByTime(1000);
    enCours.mettreEnArrierePlan();
    dire(numero, 'en-cours');
    vi.advanceTimersByTime(5000);
    expect(enCours.tache).toBeUndefined();
  });
});
