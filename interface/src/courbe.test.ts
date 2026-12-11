import { describe, expect, it } from 'vitest';
import { memesPoints, resume, verifierCourbe, vitesseA } from './courbe';

const p = (temperature: number, vitesse: number) => ({ temperature, vitesse });

describe('courbe de ventilation', () => {
  it('accepte une courbe cohérente', () => {
    expect(verifierCourbe([p(45, 35), p(60, 50), p(70, 65), p(80, 85)])).toBe('');
  });

  it('refuse ce que Rust refuse', () => {
    const mauvaises: ReturnType<typeof p>[][] = [
      [p(50, 40)],
      [p(50, 40), p(50, 60)],
      [p(50, 60), p(70, 40)],
      [p(10, 40), p(70, 60)],
      [p(50, 40), p(99, 60)],
      [p(50, 40), p(70, 120)],
      [p(50.5, 40), p(70, 60)],
      Array.from({ length: 7 }, (_, i) => p(30 + i * 5, 40 + i)),
    ];
    for (const courbe of mauvaises) expect(verifierCourbe(courbe), JSON.stringify(courbe)).not.toBe('');
  });

  it("une case de saisie vidée n'est pas un nombre", () => {
    expect(verifierCourbe([{ temperature: Number.NaN, vitesse: 40 }, p(70, 60)])).not.toBe('');
  });

  it("s'interpole entre les points comme Rust", () => {
    const essai = [p(50, 40), p(70, 60), p(80, 90)];
    const attendues: [number, number][] = [[40, 40], [50, 40], [60, 50], [75, 75], [71, 63], [95, 90]];
    for (const [t, v] of attendues) expect(vitesseA(essai, t), `à ${t} °C`).toBe(v);
  });

  it('se résume et se compare', () => {
    expect(resume([p(45, 35), p(60, 50)])).toBe('45 °C → 35 % · 60 °C → 50 %');
    expect(memesPoints([p(45, 35)], [p(45, 35)])).toBe(true);
    expect(memesPoints([p(45, 35)], [p(45, 36)])).toBe(false);
  });
});
