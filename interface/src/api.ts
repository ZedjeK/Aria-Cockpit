// Les commandes Rust de l'appli que l'interface peut appeler (appli\src\), avec leurs types. Celles du socle
// viennent du paquet aria-interface. Une commande ajoutée ici doit aussi l'être dans appli\build.rs et dans
// appli\capabilities\principale.json.
import { invoke } from '@tauri-apps/api/core';

/** Une rubrique de la fiche : « Processeur », son nom, des précisions. */
export interface Rubrique {
  titre: string;
  principal: string;
  details: string[];
}

export type Gravite = 'conforme' | 'info' | 'attention' | 'critique';

/** Le résultat d'une vérification du diagnostic. */
export interface Constat {
  id: string;
  titre: string;
  gravite: Gravite;
  detail: string;
  conseil: string | null;
  etapes: string[];
  /** La correction se fait dans le BIOS. */
  bios: boolean;
}

export interface Analyse {
  /** Millisecondes depuis 1970. */
  quand: number;
  rubriques: Rubrique[];
  constats: Constat[];
  accesBios: string;
  redemarrageBiosPossible: boolean;
  profil: { avertissements: string[] };
}

export const analyserPc = (relancer: boolean): Promise<Analyse> => invoke<Analyse>('analyser_pc', { relancer });

export const redemarrerDansLeBios = (): Promise<void> => invoke<void>('redemarrer_dans_le_bios');

/** Une mesure en direct de la carte graphique. */
export interface Mesure {
  cle: string;
  libelle: string;
  valeur: string;
  unite: string;
  detail: string;
  /** Part du maximum, de 0 à 1. */
  part: number;
  chaud: boolean;
}

export const mesurerLaCarte = (): Promise<Mesure[]> => invoke<Mesure[]>('mesurer_la_carte');

export const exporterLaFiche = (masquer: boolean): Promise<string> => invoke<string>('exporter_la_fiche', { masquer });

export type Categorie = 'Windows' | 'Battery' | 'Nvidia' | 'Privacy' | 'Startup' | 'Apps';

/** Un réglage face à ce PC. */
export interface Reglage {
  id: string;
  nom: string;
  categorie: Categorie;
  redemarrage: boolean;
  /** Coché d'office quand il est proposé. */
  coche: boolean;
  actuelle: string | null;
  cible: string | null;
  motif: string | null;
  sansObjet: string | null;
  erreur: string | null;
  aChanger: boolean;
}

export interface Resultat {
  nom: string;
  statut: 'modifie' | 'echec';
  avant: string;
  apres: string;
  erreur: string | null;
  redemarrage: boolean;
}

export interface Bilan {
  resultats: Resultat[];
  sauvegarde: string | null;
  pointCree: boolean;
  pointMessage: string;
  erreur: string | null;
}

export interface Sauvegarde {
  nom: string;
  quand: string;
  motif: string;
  ordinateur: string;
  nombre: number;
}

export interface Restaurable {
  id: string;
  nom: string;
  categorie: Categorie;
  valeur: string | null;
  actuelle: string | null;
  impossible: string | null;
}

export const planDesReglages = (): Promise<Reglage[]> => invoke<Reglage[]>('plan_des_reglages');
export const appliquerLesReglages = (ids: string[]): Promise<Bilan> => invoke<Bilan>('appliquer_les_reglages', { ids });
export const listerLesSauvegardes = (): Promise<Sauvegarde[]> => invoke<Sauvegarde[]>('lister_les_sauvegardes');
export const examinerLaSauvegarde = (nom: string): Promise<Restaurable[]> =>
  invoke<Restaurable[]>('examiner_la_sauvegarde', { nom });
export const restaurerLaSauvegarde = (nom: string, ids: string[]): Promise<Bilan> =>
  invoke<Bilan>('restaurer_la_sauvegarde', { nom, ids });
export const creerUnPointDeRestauration = (): Promise<string> => invoke<string>('creer_un_point_de_restauration');

export interface EtatGpu {
  puissanceMw: number;
  plafondMhz: number;
  decalageCoeur: number;
  decalageMemoire: number;
  auDemarrage: boolean;
}

export interface VueReglage {
  identite: { nom: string; uuid: string; pilote: string };
  bornes: {
    puissanceMinMw: number;
    puissanceMaxMw: number;
    puissanceUsineMw: number;
    frequenceMin: number;
    frequenceMax: number;
    coeurMin: number;
    coeurMax: number;
    memoireMin: number;
    memoireMax: number;
    plafondPossible: boolean;
    puissanceReglable: boolean;
  };
  actuel: EtatGpu;
  actuelTexte: string;
  origineTexte: string | null;
  autreCarte: string | null;
  profils: { nom: string; etat: EtatGpu; texte: string; details: string }[];
  incidents: { quand: string; genre: string; evenements: number }[];
  conseil: string | null;
  tacheAReparer: string | null;
  demarrageImpossible: string | null;
}

export const etatDuReglageGpu = (): Promise<VueReglage> => invoke<VueReglage>('etat_du_reglage_gpu');
export const appliquerLeReglageGpu = (cible: EtatGpu): Promise<void> => invoke<void>('appliquer_le_reglage_gpu', { cible });
export const revenirAuReglageDOrigine = (): Promise<void> => invoke<void>('revenir_au_reglage_d_origine');
export const oublierLeReglageGpu = (): Promise<void> => invoke<void>('oublier_le_reglage_gpu');
export const enregistrerUnProfilGpu = (nom: string, cible: EtatGpu): Promise<void> =>
  invoke<void>('enregistrer_un_profil_gpu', { nom, cible });
export const supprimerUnProfilGpu = (nom: string): Promise<void> => invoke<void>('supprimer_un_profil_gpu', { nom });
export const reparerLaTacheGpu = (): Promise<void> => invoke<void>('reparer_la_tache_gpu');
