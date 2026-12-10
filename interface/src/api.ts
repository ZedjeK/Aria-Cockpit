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

export interface Analyse {
  /** Millisecondes depuis 1970. */
  quand: number;
  rubriques: Rubrique[];
  profil: { avertissements: string[] };
}

export const analyserPc = (relancer: boolean): Promise<Analyse> => invoke<Analyse>('analyser_pc', { relancer });
