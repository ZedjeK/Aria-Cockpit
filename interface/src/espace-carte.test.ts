import { describe, expect, it } from 'vitest';
import type { BlocEspace } from './api';
import { GRIS, TEINTES, TUILES_MAX, disposer, parts, repartir, trace } from './espace-carte';

let numero = 0;
function bloc(poids: number, plus: Partial<BlocEspace> = {}): BlocEspace {
  numero += 1;
  return { id: numero, genre: 'dossier', nom: `d${numero}`, poids, fichiers: 1, nombre: 0, ouvrable: true, enfants: [], ...plus };
}

const dossier = (enfants: BlocEspace[]): BlocEspace => bloc(enfants.reduce((s, e) => s + e.poids, 0), { enfants });

describe('les rectangles', () => {
  it('ont une aire proportionnelle à leur valeur et restent dans le cadre', () => {
    const valeurs = [60, 25, 10, 4, 1];
    const places = repartir(valeurs, { x: 5, y: 7, l: 400, h: 200 });
    expect(places).toHaveLength(valeurs.length);
    places.forEach((p, i) => {
      expect(p.l * p.h).toBeCloseTo((valeurs[i] ?? 0) * 800, 3);
      expect(p.x).toBeGreaterThanOrEqual(5);
      expect(p.y).toBeGreaterThanOrEqual(7);
      expect(p.x + p.l).toBeLessThanOrEqual(405.001);
      expect(p.y + p.h).toBeLessThanOrEqual(207.001);
    });
  });

  it('finissent même sans place ou sans valeur', () => {
    expect(repartir([], { x: 0, y: 0, l: 10, h: 10 })).toEqual([]);
    expect(repartir([1, 2], { x: 0, y: 0, l: 0, h: 10 })).toHaveLength(2);
    expect(repartir([1e15, 1e-9, 1e-12], { x: 0, y: 0, l: 300, h: 100 })).toHaveLength(3);
  });
});

describe('la carte', () => {
  it('dessine un dossier avant ce qu’il contient, dans sa couleur', () => {
    const tuiles = disposer(dossier([dossier([bloc(50), bloc(30)]), bloc(20)]), 600, 300);
    expect(tuiles.map((t) => t.bloc.poids)).toEqual([80, 20, 50, 30]);
    expect(tuiles.map((t) => t.teinte)).toEqual([TEINTES[0], TEINTES[1], TEINTES[0], TEINTES[0]]);
    expect(tuiles.map((t) => t.ouverte)).toEqual([true, false, false, false]);
  });

  it('ne dépasse jamais sa limite de rectangles', () => {
    const large = dossier(Array.from({ length: 20 }, () => dossier(Array.from({ length: 60 }, () => bloc(10)))));
    const tuiles = disposer(large, 4000, 3000);
    expect(tuiles.length).toBeLessThanOrEqual(TUILES_MAX);
    expect(tuiles.length).toBeGreaterThan(200);
  });

  it('au-delà de huit dossiers, aucune couleur ne revient', () => {
    const tuiles = disposer(dossier(Array.from({ length: 10 }, () => bloc(10))), 900, 600);
    expect(new Set(tuiles.slice(0, 8).map((t) => t.teinte)).size).toBe(8);
    expect(tuiles.slice(8).map((t) => t.teinte)).toEqual([GRIS, GRIS]);
  });

  it('un dossier vide ne dessine rien', () => {
    expect(disposer(dossier([]), 600, 300)).toEqual([]);
    expect(disposer(dossier([bloc(0)]), 600, 300)).toEqual([]);
  });
});

describe('l’anneau', () => {
  it('montre huit parts, puis le reste compté', () => {
    const enfants = [...Array.from({ length: 10 }, () => bloc(10)), bloc(100, { genre: 'reste', nombre: 5 })];
    const liste = parts(dossier(enfants));
    expect(liste).toHaveLength(9);
    expect(liste.at(-1)).toMatchObject({ bloc: null, poids: 120, nombre: 7 });
    expect(liste.at(-1)?.fin).toBeCloseTo(1);
  });

  it('trace une part seule sans la perdre', () => {
    expect(trace(0, 1, 100, 60)).not.toContain('NaN');
    expect(trace(0, 1, 100, 60)).toContain('0 1 1');
    expect(parts(dossier([]))).toEqual([]);
  });
});
