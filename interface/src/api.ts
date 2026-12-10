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
