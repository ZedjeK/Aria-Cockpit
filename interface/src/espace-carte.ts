// La carte et l'anneau de l'espace disque, sans rien d'affiché : où va chaque rectangle, où va chaque part, de quelle
// couleur. Rust a déjà réuni les éléments trop légers (disque/src/carte.rs).
import type { BlocEspace } from './api';

/** Huit teintes au plus, dans cet ordre : voisines, elles se distinguent aussi pour un œil daltonien. */
export const TEINTES = ['#338ced', '#e76624', '#00a888', '#d28e05', '#e24d8b', '#0aac23', '#9887ef', '#eb6263'] as const;
/** Les fichiers posés dans le dossier, les petits éléments réunis, et les dossiers au-delà du huitième. */
export const GRIS = '#93a8c8';
const GRIS_RESTE = '#5a7399';

/** Au-delà, un dossier reste d'un seul tenant sur la carte au lieu de montrer ce qu'il contient. */
export const TUILES_MAX = 300;
/** Le bandeau du nom d'un dossier dont on dessine l'intérieur, et le bord autour. */
const ENTETE = 17;
const MARGE = 2;
/** Un dossier plus petit que cela, en pixels, ne montre pas son intérieur. */
const COTE_MIN = 36;

interface Rectangle {
  readonly x: number;
  readonly y: number;
  readonly l: number;
  readonly h: number;
}

export interface Tuile extends Rectangle {
  readonly cle: string;
  readonly bloc: BlocEspace;
  readonly teinte: string;
  /** Son intérieur est dessiné par-dessus. */
  readonly ouverte: boolean;
}

/** Le pire rapport entre les côtés d'une rangée de rectangles posée sur un bord. */
function pire(somme: number, min: number, max: number, cote: number): number {
  const bord = cote * cote;
  const aire = somme * somme;
  return Math.max((bord * max) / aire, aire / (bord * min));
}

/**
 * Répartit des valeurs positives, de la plus grande à la plus petite, dans un rectangle : une aire par valeur, dans le
 * même ordre, aussi proche du carré que possible (Bruls, Huizing et van Wijk, 2000).
 */
export function repartir(valeurs: readonly number[], cadre: Rectangle): Rectangle[] {
  let { x, y, l, h } = cadre;
  const total = valeurs.reduce((s, v) => s + v, 0);
  if (total <= 0 || l <= 0 || h <= 0) return valeurs.map(() => ({ x, y, l: 0, h: 0 }));
  const aires = valeurs.map((v) => (v * l * h) / total);
  const places: Rectangle[] = [];
  while (places.length < aires.length) {
    const cote = Math.min(l, h);
    const rangee: number[] = [];
    let somme = 0;
    let score = Infinity;
    for (const aire of aires.slice(places.length)) {
      const essai = pire(somme + aire, aire, rangee[0] ?? aire, cote);
      if (essai > score) break;
      score = essai;
      somme += aire;
      rangee.push(aire);
    }
    // Les arrondis peuvent ne rien laisser au dernier : il garde une place vide, et la boucle finit.
    if (rangee.length === 0 || cote <= 0) {
      places.push({ x, y, l: 0, h: 0 });
      continue;
    }
    const epaisseur = somme / cote;
    let avance = 0;
    for (const aire of rangee) {
      const longueur = aire / epaisseur;
      places.push(
        l >= h ? { x, y: y + avance, l: epaisseur, h: longueur } : { x: x + avance, y, l: longueur, h: epaisseur },
      );
      avance += longueur;
    }
    if (l >= h) {
      x += epaisseur;
      l = Math.max(0, l - epaisseur);
    } else {
      y += epaisseur;
      h = Math.max(0, h - epaisseur);
    }
  }
  return places;
}

/** Les plus lourds d'abord, les vides laissés : les petits éléments réunis peuvent peser plus qu'un dossier. */
function enfantsTries(bloc: BlocEspace): BlocEspace[] {
  return bloc.enfants.filter((e) => e.poids > 0).sort((a, b) => b.poids - a.poids);
}

/** Les huit dossiers les plus lourds ont leur couleur, la même sur la carte et sur l'anneau. */
function teintes(enfants: readonly BlocEspace[]): string[] {
  let rang = 0;
  return enfants.map((e) => {
    if (e.genre === 'reste') return GRIS_RESTE;
    return e.genre === 'dossier' ? (TEINTES[rang++] ?? GRIS) : GRIS;
  });
}

/** Les rectangles de la carte : un dossier vient toujours avant ce qu'il contient. */
export function disposer(racine: BlocEspace, largeur: number, hauteur: number): Tuile[] {
  const tuiles: Tuile[] = [];
  const aOuvrir: { rang: number; enfants: BlocEspace[] }[] = [];

  function poser(enfants: readonly BlocEspace[], couleurs: readonly string[], cadre: Rectangle): void {
    repartir(
      enfants.map((e) => e.poids),
      cadre,
    ).forEach((place, i) => {
      const bloc = enfants[i];
      if (!bloc || place.l < 2 || place.h < 2) return;
      const interieur = enfantsTries(bloc);
      if (interieur.length > 0 && place.l > COTE_MIN && place.h > COTE_MIN) {
        aOuvrir.push({ rang: tuiles.length, enfants: interieur });
      }
      tuiles.push({ ...place, cle: `${bloc.genre}${bloc.id}`, bloc, teinte: couleurs[i] ?? GRIS, ouverte: false });
    });
  }

  const premiers = enfantsTries(racine);
  poser(premiers, teintes(premiers), { x: 0, y: 0, l: largeur, h: hauteur });
  while (aOuvrir.length > 0) {
    // Le plus lourd d'abord : c'est lui qui a le plus de place à montrer.
    aOuvrir.sort((a, b) => (tuiles[a.rang]?.bloc.poids ?? 0) - (tuiles[b.rang]?.bloc.poids ?? 0));
    const suivant = aOuvrir.pop();
    const tuile = suivant && tuiles[suivant.rang];
    if (!tuile || tuiles.length + suivant.enfants.length > TUILES_MAX) continue;
    tuiles[suivant.rang] = { ...tuile, ouverte: true };
    poser(
      suivant.enfants,
      suivant.enfants.map(() => tuile.teinte),
      { x: tuile.x + MARGE, y: tuile.y + ENTETE, l: tuile.l - 2 * MARGE, h: tuile.h - ENTETE - MARGE },
    );
  }
  return tuiles;
}

export interface Part {
  readonly cle: string;
  /** Rien pour les petits éléments réunis : ils ne se choisissent pas. */
  readonly bloc: BlocEspace | null;
  readonly poids: number;
  /** Combien d'éléments la dernière part réunit. */
  readonly nombre: number;
  readonly teinte: string;
  /** En tours, depuis le haut, dans le sens des aiguilles d'une montre. */
  readonly debut: number;
  readonly fin: number;
}

/** Les parts de l'anneau : les huit plus lourdes, puis tout le reste. */
export function parts(racine: BlocEspace): Part[] {
  const enfants = enfantsTries(racine);
  const couleurs = teintes(enfants);
  const total = enfants.reduce((s, e) => s + e.poids, 0);
  const liste: Omit<Part, 'debut' | 'fin'>[] = [];
  let poids = 0;
  let nombre = 0;
  enfants.forEach((bloc, i) => {
    if (bloc.genre !== 'reste' && liste.length < TEINTES.length) {
      liste.push({ cle: `${bloc.genre}${bloc.id}`, bloc, poids: bloc.poids, nombre: 0, teinte: couleurs[i] ?? GRIS });
    } else {
      poids += bloc.poids;
      nombre += bloc.genre === 'reste' ? bloc.nombre : 1;
    }
  });
  if (poids > 0) liste.push({ cle: 'reste', bloc: null, poids, nombre, teinte: GRIS_RESTE });
  let tour = 0;
  return liste.map((p) => {
    const debut = tour;
    tour += p.poids / total;
    return { ...p, debut, fin: tour };
  });
}

/** Le tracé SVG d'une part, entre deux rayons, autour de (0, 0). */
export function trace(debut: number, fin: number, exterieur: number, interieur: number): string {
  // Un tour complet n'a ni début ni fin : son arc ne se dessinerait pas.
  const bout = Math.min(fin, debut + 0.9999);
  const point = (tour: number, rayon: number): string => {
    const angle = tour * 2 * Math.PI;
    return `${(rayon * Math.sin(angle)).toFixed(2)},${(-rayon * Math.cos(angle)).toFixed(2)}`;
  };
  const grand = bout - debut > 0.5 ? 1 : 0;
  return (
    `M${point(debut, exterieur)}A${exterieur},${exterieur} 0 ${grand} 1 ${point(bout, exterieur)}` +
    `L${point(bout, interieur)}A${interieur},${interieur} 0 ${grand} 0 ${point(debut, interieur)}Z`
  );
}
