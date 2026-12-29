import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ApercuMenage, BilanMenage, CopieEspace, DoublonsEspace, LigneEspace } from './api';
import * as api from './api';
import { cocheDeLaRangee, cocheDeLaTrouvaille } from './espace';
import { espace } from './espace.svelte';

vi.mock('aria-interface', () => ({ choisirDossier: vi.fn(), messageErreur: (e: unknown) => String(e) }));
vi.mock('./api');

const ligne = (genre: LigneEspace['genre'], id: number, nom: string, taille: number): LigneEspace => ({
  genre,
  id,
  nom,
  taille,
  place: taille,
  fichiers: 1,
  dossiers: 0,
  illisibles: 0,
  liens: 0,
  modifie: 0,
  ouvrable: genre !== 'fichier',
  nombre: 0,
});
const racine = ligne('dossier', 0, 'D:\\', 100);
const jeux = ligne('dossier', 1, 'Jeux', 60);
const vieux = ligne('dossier', 2, 'vieux', 50);
const films = ligne('dossier', 3, 'Films', 40);
const fils = new Map([racine, jeux, vieux, films].map((l) => [l.id, l.id === 2 ? [racine, jeux, vieux] : l.id === 0 ? [racine] : [racine, l]]));
const apercu: ApercuMenage = {
  numero: 7,
  elements: [],
  nombre: 1,
  dossiers: 1,
  fichiers: 1,
  taille: 60,
  place: 60,
  compris: 0,
  ecartes: [],
  nombreEcartes: 0,
  incomplet: false,
  doublons: 0,
};
const bilan = (plus: Partial<BilanMenage>): BilanMenage => ({
  partis: [{ genre: 'dossier', dossier: 1, nom: '', chemin: 'D:\\Jeux', perdu: false }],
  taille: 60,
  place: 60,
  restes: [],
  nombreRestes: 0,
  annule: false,
  racine: ligne('dossier', 0, 'D:\\', 40),
  ...plus,
});
const cocherTout = (): void =>
  espace.cocher(espace.rangees.map(cocheDeLaRangee).filter((c) => c !== null), true);

describe('le ménage', () => {
  beforeEach(async () => {
    vi.mocked(api.disquesDuPc).mockResolvedValue([]);
    vi.mocked(api.analyserLEspace).mockResolvedValue({
      numero: 1,
      arretee: false,
      dureeMs: 1,
      racine,
      filtres: { exclure: [], inclure: [], expression: '', tailleMin: 0, ageMinJours: 0 },
    });
    vi.mocked(api.contenuDuDossier).mockImplementation((_, id) =>
      Promise.resolve(id === 0 ? [jeux, films] : id === 1 ? [vieux] : []),
    );
    vi.mocked(api.carteDuDossier).mockImplementation((_, id) =>
      Promise.resolve({ id, genre: 'dossier', nom: '', poids: 1, fichiers: 1, nombre: 0, ouvrable: true, enfants: [] }),
    );
    vi.mocked(api.filDuDossier).mockImplementation((_, id) => Promise.resolve(fils.get(id) ?? []));
    vi.mocked(api.apercuDuMenage).mockResolvedValue(apercu);
    vi.mocked(api.mettreALaCorbeille).mockClear();
    await espace.analyser({ genre: 'pc' });
    await espace.choisir({ genre: 'dossier', id: 2, nom: '' });
    await espace.voir(2);
    cocherTout();
  });

  it('attend l’accord, puis ne renvoie que le numéro de l’aperçu', async () => {
    await espace.preparerLeMenage();
    expect(api.apercuDuMenage).toHaveBeenLastCalledWith(1, [
      { genre: 'dossier', id: 1 },
      { genre: 'dossier', id: 2 },
      { genre: 'dossier', id: 3 },
    ]);
    expect(espace.apercu).toEqual(apercu);
    expect(api.mettreALaCorbeille).not.toHaveBeenCalled();
    vi.mocked(api.mettreALaCorbeille).mockResolvedValue(bilan({}));
    await espace.mettreALaCorbeille();
    expect(api.mettreALaCorbeille).toHaveBeenCalledExactlyOnceWith(7);
    expect(espace.apercu).toBeNull();
  });

  it('retire de toutes les vues ce qui est parti', async () => {
    await espace.preparerLeMenage();
    vi.mocked(api.contenuDuDossier).mockResolvedValue([films]);
    vi.mocked(api.mettreALaCorbeille).mockResolvedValue(bilan({}));
    await espace.mettreALaCorbeille();
    expect(espace.rangees.map((r) => r.ligne.nom)).toEqual(['D:\\', 'Films']);
    expect(espace.bilan?.racine.taille).toBe(40);
    expect([espace.choix, espace.coches.size, espace.carte?.id]).toEqual([null, 0, 0]);
    expect(espace.erreur).toBe('');
  });

  it('garde coché ce qui n’est pas parti quand on annule', async () => {
    await espace.preparerLeMenage();
    vi.mocked(api.mettreALaCorbeille).mockResolvedValue(bilan({ annule: true }));
    await espace.mettreALaCorbeille();
    expect([...espace.coches.values()].map((c) => c.chemin)).toEqual(['D:\\Films']);
  });

  it('dit un refus et ne perd rien', async () => {
    await espace.preparerLeMenage();
    vi.mocked(api.mettreALaCorbeille).mockRejectedValue('Cet aperçu n’est plus à jour : rouvre-le.');
    await espace.mettreALaCorbeille();
    expect(espace.erreurDuMenage).toContain('plus à jour');
    expect([espace.coches.size, espace.menageEnCours]).toEqual([3, false]);
  });

  describe('avec des doublons', () => {
    const copie = (dossier: number, nom: string): CopieEspace => ({
      genre: 'fichier',
      dossier,
      chemin: dossier === 1 ? 'D:\\Jeux' : 'D:\\Films',
      nom,
      taille: 5,
      place: 5,
      modifie: 0,
      protegee: null,
    });
    const copies = [copie(1, 'a'), copie(3, 'b')];
    const doublons: DoublonsEspace = {
      groupes: [{ empreinte: 'aa', poids: 5, taille: 5, place: 5, nombre: 2, copies }],
      nombre: 1,
      enTrop: 1,
      taille: 5,
      place: 5,
      illisibles: 0,
      enLigne: 0,
      arretee: false,
    };
    const coches = copies.map(cocheDeLaTrouvaille).filter((c) => c !== null);

    beforeEach(async () => {
      espace.toutDecocher();
      vi.mocked(api.chercherLesDoublons).mockResolvedValue(doublons);
      await espace.chercherDesDoublons();
    });

    it('cherche avec la taille saisie, en octets', () => {
      expect(api.chercherLesDoublons).toHaveBeenLastCalledWith(1, 0, 1024 * 1024);
    });

    it('refuse de cocher la dernière copie, d’où que vienne la demande', () => {
      espace.cocher(coches, true);
      expect([...espace.coches.keys()]).toEqual(['f1/a']);
      expect(espace.erreurDuMenage).toContain('Une copie au moins reste');
      // Décocher l'autre libère celle-ci.
      espace.cocher(coches.slice(0, 1), false);
      espace.cocher(coches.slice(1), true);
      expect([[...espace.coches.keys()], espace.erreurDuMenage]).toEqual([['f3/b'], '']);
    });

    it('relit les groupes après un départ, et ne montre jamais une copie partie', async () => {
      vi.mocked(api.doublonsDeLEspace).mockResolvedValue({ ...doublons, groupes: [], nombre: 0 });
      vi.mocked(api.mettreALaCorbeille).mockResolvedValue(bilan({}));
      espace.garderDansChaqueGroupe('recente');
      await espace.preparerLeMenage();
      await espace.mettreALaCorbeille();
      expect(espace.doublons?.nombre).toBe(0);
      await espace.chercherDesDoublons();
      vi.mocked(api.doublonsDeLEspace).mockRejectedValue('illisible');
      espace.garderDansChaqueGroupe('recente');
      await espace.preparerLeMenage();
      await espace.mettreALaCorbeille();
      expect([espace.doublons, espace.erreur]).toEqual([null, 'illisible']);
    });
  });
});
