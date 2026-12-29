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
  /** Rien n’a pu être lu sans les droits : la page propose de le faire. */
  aLire: boolean;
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

export const lireLaLimiteDeCharge = (): Promise<void> => invoke<void>('lire_la_limite_de_charge');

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
  /** Le dernier résultat d'Équilibre, tant qu'il n'est pas dans les profils. */
  resultatAEnregistrer: { nom: string; texte: string; details: string } | null;
  incidents: IncidentGpu[];
  conseil: string | null;
  tacheAReparer: string | null;
  demarrageImpossible: string | null;
  /** L'overclock de NVIDIA App, quand il est actif : il se superpose au réglage d'Aria. */
  nvidiaApp: string | null;
}

/** Un plantage du pilote noté par Windows, avec ce que la personne en dit. */
export interface IncidentGpu {
  /** Repère l'incident pour sa note : l'heure de sa première ligne. */
  cle: string;
  quand: string;
  genre: string;
  evenements: number;
  /** Le réglage d'Aria en place à ce moment-là. */
  reglage: string | null;
  /** Ce que la personne faisait. */
  note: string;
}

export const etatDuReglageGpu = (): Promise<VueReglage> => invoke<VueReglage>('etat_du_reglage_gpu');
export const appliquerLeReglageGpu = (cible: EtatGpu): Promise<void> => invoke<void>('appliquer_le_reglage_gpu', { cible });
export const revenirAuReglageDOrigine = (): Promise<void> => invoke<void>('revenir_au_reglage_d_origine');
export const oublierLeReglageGpu = (): Promise<void> => invoke<void>('oublier_le_reglage_gpu');
export const enregistrerUnProfilGpu = (nom: string, cible: EtatGpu): Promise<void> =>
  invoke<void>('enregistrer_un_profil_gpu', { nom, cible });
export const enregistrerLEquilibreGpu = (): Promise<void> => invoke<void>('enregistrer_l_equilibre_gpu');
export const supprimerUnProfilGpu = (nom: string): Promise<void> => invoke<void>('supprimer_un_profil_gpu', { nom });
export const noterUnIncident = (cle: string, note: string): Promise<void> => invoke<void>('noter_un_incident', { cle, note });
export const rapportDesIncidents = (): Promise<string> => invoke<string>('rapport_des_incidents');
export const reparerLaTacheGpu = (): Promise<void> => invoke<void>('reparer_la_tache_gpu');

export type Objectif = 'equilibre' | 'economie' | 'performance';

/** La réponse à un écran de l'assistant. */
export type Choix =
  | 'ouvrirNvidia'
  | 'verifier'
  | 'continuer'
  | 'fermer'
  | 'oui'
  | 'non'
  | 'garderCePalier'
  | 'plusPrudent'
  | 'refaire'
  | 'testerMemoire'
  | 'baisserLesWatts'
  | 'terminer'
  | 'retourEquilibre'
  | 'valider'
  | 'garderAuDemarrage'
  | 'garderJusquAuRedemarrage'
  | 'voirLeRapport'
  | 'enregistrerProfil'
  | 'toutAnnuler';

export interface Ligne {
  etape: string;
  reglage: string;
  /** FPS, ou débit de la mémoire. */
  mesure: string;
  watts: string;
  temperature: string;
  verdict: string;
  ton: 'reference' | 'bon' | 'refus' | 'neutre';
  /** Pourquoi l'étape est refusée ; vide sinon. */
  cause: string;
}

export interface Ecran {
  mode: string;
  avancement: 'controles' | 'depart' | 'paliers' | 'memoire' | 'validation' | 'fin';
  resultats: Ligne[];
  vue: 'controle' | 'mesure' | 'verdict' | 'question' | 'termine';
  titre: string;
  texte: string;
  detail: string;
  /** Pendant une mesure : ce qu'elle fait, et le réglage en place. */
  phrase: string;
  reglage: string;
  /** Les réserves sur ce passage. */
  notes: string[];
  tuiles: { titre: string; valeur: string; unite: string; note: string }[];
  alertes: { titre: string; detail: string; conseil: string }[];
  avis: { genre: 'inconnu' | 'neVautPasLeCoup' | 'cher' | 'vautLeCoup'; titre: string; details: string[] } | null;
  boutons: { choix: Choix; libelle: string; principal: boolean }[];
}

export interface VueAssistant {
  enCours: boolean;
  /** Pourquoi l'assistant ne peut pas démarrer. */
  indisponible: string | null;
  /** Change à chaque écran. */
  numero: number;
  ecran: Ecran | null;
  /** Secondes relevées et prévues de la mesure en cours. */
  faites: number | null;
  prevues: number | null;
  /** La carte à l'instant, pendant une passe. */
  direct: { temperature: number | null; watts: number | null; frequence: number | null; charge: number | null } | null;
  equilibre: { debloque: boolean; texte: string } | null;
  carte: { sansPlafond: boolean; puissanceMaxW: number; puissanceUsineW: number };
  surBatterie: boolean;
  /** Une carte NVIDIA répond : le banc d'essai peut se tester, même sans installer l'appli. */
  bancPossible: boolean;
}

export const etatDeLAssistant = (): Promise<VueAssistant> => invoke<VueAssistant>('etat_de_l_assistant');

export const commencerLAssistant = (objectif: Objectif): Promise<void> =>
  invoke<void>('commencer_l_assistant', { objectif });

export const repondreALAssistant = (numero: number, choix: Choix): Promise<void> =>
  invoke<void>('repondre_a_l_assistant', { numero, choix });

/** Un contrôle du test du banc d'essai. */
export interface LigneEssai {
  nom: string;
  verdict: 'reussi' | 'aSurveiller' | 'nonTeste' | 'carteInstable' | 'piloteArrete' | 'bancEnPanne';
  /** Le verdict en toutes lettres. */
  libelle: string;
  detail: string;
}

export interface EssaiDuBanc {
  conclusion: 'reussi' | 'aSurveiller' | 'arrete' | 'carte' | 'pilote' | 'banc';
  titre: string;
  explication: string;
  lignes: LigneEssai[];
  /** Le texte à copier, sans rien d'identifiant. */
  rapport: string;
}

/** Joue les contrôles du banc d'essai, en court, sans toucher aux réglages de la carte. */
export const testerLeBanc = (): Promise<EssaiDuBanc> => invoke<EssaiDuBanc>('tester_le_banc');

export const arreterLaMesure = (): Promise<void> => invoke<void>('arreter_la_mesure');

/** Un assistant n'est pas allé au bout : le réglage qu'on peut remettre. */
export interface Interrompu {
  /** « 11/12 à 21:00 ». */
  quand: string | null;
  avant: string;
}

export const interruptionDeLAssistant = (): Promise<Interrompu | null> =>
  invoke<Interrompu | null>('interruption_de_l_assistant');

export const reprendreApresInterruption = (remettre: boolean): Promise<void> =>
  invoke<void>('reprendre_apres_interruption', { remettre });

/** Un point d'une courbe de ventilation : à `temperature` °C, les ventilateurs tournent à `vitesse` %. */
export interface PointCourbe {
  temperature: number;
  vitesse: number;
}

export interface CourbeVue {
  nom: string;
  points: PointCourbe[];
  /** Une des courbes toutes faites, que la personne ne modifie pas. */
  faite: boolean;
}

/** La courbe qui tient les ventilateurs. */
export interface CourbeEnPlace {
  nom: string;
  points: PointCourbe[];
  /** Elle repart à chaque ouverture de l'appli. */
  garder: boolean;
}

/** Ce que la courbe fait à l'instant : relu chaque seconde, sans toucher la carte. */
export interface DirectVentilation {
  enPlace: CourbeEnPlace | null;
  releve: { temperature: number | null; imposee: number | null } | null;
  /** Pourquoi la courbe s'est arrêtée sans qu'on le lui demande. */
  echec: string | null;
}

export interface VueVentilation {
  indisponible: string | null;
  ventilateurs: number;
  min: number;
  max: number;
  direct: DirectVentilation;
  /** La dernière courbe choisie, tenue ou non. */
  derniere: CourbeEnPlace | null;
  toutesFaites: CourbeVue[];
  mesCourbes: CourbeVue[];
  /** Un autre outil, ou un arrêt brutal, a laissé les ventilateurs en manuel. */
  autreOutil: boolean;
  note: string | null;
}

export const etatDeLaVentilation = (): Promise<VueVentilation> => invoke<VueVentilation>('etat_de_la_ventilation');
export const directDeLaVentilation = (): Promise<DirectVentilation> =>
  invoke<DirectVentilation>('direct_de_la_ventilation');
export const appliquerLaCourbe = (nom: string, points: PointCourbe[], garder: boolean): Promise<void> =>
  invoke<void>('appliquer_la_courbe', { nom, points, garder });
export const rendreLaMainAuPilote = (): Promise<void> => invoke<void>('rendre_la_main_au_pilote');
export const enregistrerUneCourbe = (nom: string, points: PointCourbe[]): Promise<void> =>
  invoke<void>('enregistrer_une_courbe', { nom, points });
export const supprimerUneCourbe = (nom: string): Promise<void> => invoke<void>('supprimer_une_courbe', { nom });

export type GenreNettoyage =
  | 'fichiersTemporaires'
  | 'distribution'
  | 'composants'
  | 'cachesAnciens'
  | 'caches'
  | 'plantages'
  | 'miniatures'
  | 'ancienWindows';

/** Un élément du nettoyage, avec ce que l'analyse a trouvé. */
export interface ElementNettoyage {
  genre: GenreNettoyage;
  titre: string;
  description: string;
  parDefaut: boolean;
  /** Taille récupérable ; `null` si elle ne se connaît qu'après. */
  octets: number | null;
  fichiers: number;
  avertissement: string | null;
  /** Peut prendre plusieurs minutes. */
  long: boolean;
}

export interface ResultatNettoyage {
  genre: GenreNettoyage;
  titre: string;
  statut: 'fait' | 'enPartie' | 'echec';
  liberes: number;
  fichiers: number;
  ignores: number;
  erreur: string | null;
}

export interface BilanNettoyage {
  resultats: ResultatNettoyage[];
  liberes: number;
  /** Le rapport texte, rangé dans Rapports. */
  rapport: string | null;
}

export const analyserLeNettoyage = (): Promise<{ elements: ElementNettoyage[] }> =>
  invoke<{ elements: ElementNettoyage[] }>('analyser_le_nettoyage');
export const nettoyerLePc = (genres: GenreNettoyage[]): Promise<BilanNettoyage> =>
  invoke<BilanNettoyage>('nettoyer_le_pc', { genres });

/** Le dernier pilote Game Ready publié par NVIDIA. */
export interface PiloteGameReady {
  version: string;
  /** « 06/10/2026 » ; vide si la date n'a pas pu se lire. */
  date: string;
  /** Vide si le service n'a pas donné d'adresse HTTPS. */
  telechargement: string;
  details: string | null;
  taille: string | null;
}

export interface VuePiloteNvidia {
  carte: string;
  installe: string | null;
  dernier: PiloteGameReady | null;
  plusRecent: boolean;
  /** Pourquoi la vérification n'a pas abouti. */
  erreur: string | null;
}

export interface VueBios {
  version: string;
  detail: string;
  /** Une recherche chez le fabricant, à ouvrir dans le navigateur. */
  recherche: string;
}

/** `null` : pas de carte NVIDIA. Une connexion vers le site de NVIDIA, à la demande. */
export const verifierLePiloteNvidia = (): Promise<VuePiloteNvidia | null> =>
  invoke<VuePiloteNvidia | null>('verifier_le_pilote_nvidia');
export const situerLeBios = (): Promise<VueBios> => invoke<VueBios>('situer_le_bios');

export interface DrapeauxMiseAJour {
  securite: boolean;
  redemarrage: boolean;
  /** Une nouvelle version de Windows. */
  majeure: boolean;
  /** Une préversion facultative. */
  facultative: boolean;
  pilote: boolean;
  definitions: boolean;
}

/** Une mise à jour proposée par Windows Update. */
export interface MiseAJourWindows {
  cle: string;
  titre: string;
  kb: string | null;
  raison: string;
  octets: number;
  drapeaux: DrapeauxMiseAJour;
  /** Cochée d'office : jamais un pilote, une nouvelle version de Windows ni une préversion. */
  parDefaut: boolean;
  details: string | null;
  lien: string | null;
  failles: string[];
}

export interface ResultatWindowsUpdate {
  cle: string;
  titre: string;
  statut: 'installee' | 'dejaAJour' | 'echec' | 'annulee';
  erreur: string | null;
  redemarrage: boolean;
}

export interface BilanWindowsUpdate {
  resultats: ResultatWindowsUpdate[];
  /** Le point de restauration créé avant, ou la raison pour laquelle il ne l'a pas été. */
  pointDeRestauration: string;
  pointCree: boolean;
  redemarrage: boolean;
}

export interface OperationWindowsUpdate {
  quand: string;
  titre: string;
  desinstallation: boolean;
  issue: 'reussie' | 'reussieAvecErreurs' | 'echouee' | 'interrompue' | 'enCours';
  /** Installée depuis Aria Cockpit, et non par Windows lui-même en arrière-plan. */
  parAria: boolean;
  lien: string | null;
}

export interface HistoriqueWindowsUpdate {
  operations: OperationWindowsUpdate[];
  /** Définitions de Defender masquées : seule la plus récente est gardée. */
  definitionsRegroupees: number;
}

/** Une recherche de 10 à 60 s, vers les serveurs de Microsoft : à la demande. */
export const chercherLesMisesAJourWindows = (): Promise<MiseAJourWindows[]> =>
  invoke<MiseAJourWindows[]>('chercher_les_mises_a_jour_windows');
export const installerLesMisesAJourWindows = (cles: string[]): Promise<BilanWindowsUpdate> =>
  invoke<BilanWindowsUpdate>('installer_les_mises_a_jour_windows', { cles });
export const historiqueDeWindowsUpdate = (): Promise<HistoriqueWindowsUpdate> =>
  invoke<HistoriqueWindowsUpdate>('historique_de_windows_update');

/** Une application qui a une nouvelle version, d'après winget. */
export interface PaquetApplication {
  id: string;
  nom: string;
  /** `null` : winget ne connaît pas la version installée. */
  installee: string | null;
  disponible: string;
  source: string | null;
  raison: string;
  /** La version installée est inconnue : la mise à jour peut réinstaller la même. */
  inconnue: boolean;
  parDefaut: boolean;
}

export interface RechercheApplis {
  paquets: PaquetApplication[];
  /** Ce que winget a donné mais qu'on ne propose pas, avec la raison. */
  ignores: { nom: string; raison: string }[];
}

export interface NotesAppli {
  adresse: string | null;
  texte: string | null;
}

export interface BilanApplis {
  resultats: {
    id: string;
    nom: string;
    statut: 'installee' | 'dejaAJour' | 'echec' | 'annulee';
    erreur: string | null;
    redemarrage: boolean;
  }[];
  pointDeRestauration: string;
  pointCree: boolean;
  redemarrage: boolean;
}

/** Une recherche par winget (jusqu'à 3 minutes), à la demande. */
export const chercherLesMisesAJourApplis = (): Promise<RechercheApplis> =>
  invoke<RechercheApplis>('chercher_les_mises_a_jour_applis');
export const notesDeVersionDUneAppli = (id: string, source: string | null): Promise<NotesAppli> =>
  invoke<NotesAppli>('notes_de_version_d_une_appli', { id, source });
export const installerLesMisesAJourApplis = (ids: string[]): Promise<BilanApplis> =>
  invoke<BilanApplis>('installer_les_mises_a_jour_applis', { ids });

/** Un disque du PC (disque/src/volumes.rs). */
export interface DisqueDuPc {
  chemin: string;
  nom: string;
  genre: 'fixe' | 'amovible';
  total: number;
  libre: number;
}

/** Une ligne de l'espace disque (disque/src/arbre.rs). */
export interface LigneEspace {
  /** Le dossier lui-même ; pour les autres genres, celui qui les contient. */
  id: number;
  genre: 'dossier' | 'fichiers' | 'fichier' | 'reste';
  nom: string;
  taille: number;
  place: number;
  fichiers: number;
  dossiers: number;
  illisibles: number;
  liens: number;
  /** Secondes Unix, 0 si aucune date. */
  modifie: number;
  ouvrable: boolean;
  /** Ce que réunit une ligne « reste ». */
  nombre: number;
}

export interface TriEspace {
  readonly colonne: 'nom' | 'taille' | 'place' | 'fichiers' | 'modifie';
  readonly inverse: boolean;
}

export type DemandeEspace = { genre: 'pc' } | { genre: 'disque' | 'dossier'; chemin: string };

/** Ce qu'une analyse laisse de côté (disque/src/filtre.rs). */
export interface FiltresEspace {
  readonly exclure: readonly string[];
  readonly inclure: readonly string[];
  readonly expression: string;
  /** En octets, 0 pour toutes les tailles. */
  readonly tailleMin: number;
  /** En jours, 0 pour toutes les dates. */
  readonly ageMinJours: number;
}

/** Un bloc de la carte ou de l'anneau (disque/src/carte.rs). */
export interface BlocEspace {
  /** Le dossier lui-même ; pour les autres genres, celui qui les contient. */
  id: number;
  genre: 'dossier' | 'fichiers' | 'reste';
  nom: string;
  poids: number;
  fichiers: number;
  /** Combien d'éléments un « reste » réunit. */
  nombre: number;
  ouvrable: boolean;
  enfants: BlocEspace[];
}

/** Un dossier traversé pour en atteindre un autre. */
export interface EtapeEspace {
  id: number;
  nom: string;
}

/** Un élément sorti de l'arborescence : un des plus gros fichiers, ou le résultat d'une recherche. */
export interface TrouvailleEspace {
  genre: 'dossier' | 'fichier';
  /** Le numéro du dossier lui-même, ou de celui qui contient le fichier. */
  dossier: number;
  /** Le chemin de ce qui le contient ; vide pour un disque. */
  chemin: string;
  nom: string;
  taille: number;
  place: number;
  modifie: number;
}

/** Les critères d'une recherche (disque/src/recherche.rs). Vide ou à zéro, un critère ne restreint rien. */
export interface CriteresEspace {
  readonly nom: string;
  readonly expression: boolean;
  readonly quoi: 'fichiers' | 'dossiers' | 'tout';
  /** En octets, bornes comprises. */
  readonly tailleMin: number;
  readonly tailleMax: number;
  /** En secondes Unix, bornes comprises. */
  readonly modifieMin: number;
  readonly modifieMax: number;
  readonly familles: readonly string[];
}

export interface RecolteEspace {
  /** Les plus lourds d'abord, dix mille au plus. */
  trouves: TrouvailleEspace[];
  /** Tout ce qui répond, montré ou non, et ce que cela pèse sans rien compter deux fois. */
  nombre: number;
  taille: number;
  place: number;
  illisibles: number;
  arretee: boolean;
}

/** Une extension, une famille ou une tranche d'âge, et ce qu'elle pèse (disque/src/releve.rs). */
export interface PartEspace {
  nom: string;
  taille: number;
  place: number;
  fichiers: number;
}

export interface RepartitionEspace {
  familles: (PartEspace & { extensions: PartEspace[] })[];
  /** De la tranche la plus récente à la plus ancienne. */
  ages: PartEspace[];
}

/** Une analyse finie ou arrêtée. */
export interface BilanEspace {
  numero: number;
  arretee: boolean;
  dureeMs: number;
  racine: LigneEspace;
  filtres: FiltresEspace;
}

export const disquesDuPc = (): Promise<DisqueDuPc[]> => invoke<DisqueDuPc[]>('disques_du_pc');
export const analyserLEspace = (demande: DemandeEspace, filtres: FiltresEspace): Promise<BilanEspace> =>
  invoke<BilanEspace>('analyser_l_espace', { demande, filtres });
/** La dernière analyse que l'appli garde en mémoire. */
export const derniereAnalyseDeLEspace = (): Promise<BilanEspace | null> =>
  invoke<BilanEspace | null>('derniere_analyse_de_l_espace');
export const oublierLEspace = (): Promise<void> => invoke<void>('oublier_l_espace');
export const contenuDuDossier = (
  analyse: number,
  dossier: number,
  mesure: 'taille' | 'place',
  tri: TriEspace,
  /** Le sous-dossier choisi : il se montre même au-delà des 500 premières lignes. */
  choisi: number | null,
): Promise<LigneEspace[]> => invoke<LigneEspace[]>('contenu_du_dossier', { analyse, dossier, mesure, tri, choisi });
/** Les fichiers posés directement dans un dossier, relus sur le disque. */
export const fichiersDuDossier = (
  analyse: number,
  dossier: number,
  mesure: 'taille' | 'place',
  tri: TriEspace,
  /** De même pour le fichier choisi, par son nom. */
  choisi: string | null,
): Promise<LigneEspace[]> => invoke<LigneEspace[]>('fichiers_du_dossier', { analyse, dossier, mesure, tri, choisi });
export const carteDuDossier = (analyse: number, dossier: number, mesure: 'taille' | 'place'): Promise<BlocEspace> =>
  invoke<BlocEspace>('carte_du_dossier', { analyse, dossier, mesure });
/** Les dossiers traversés de la racine de l'analyse jusqu'à celui-ci. */
export const filDuDossier = (analyse: number, dossier: number): Promise<EtapeEspace[]> =>
  invoke<EtapeEspace[]>('fil_du_dossier', { analyse, dossier });
export const plusGrosFichiers = (analyse: number): Promise<TrouvailleEspace[]> =>
  invoke<TrouvailleEspace[]>('plus_gros_fichiers', { analyse });
/** Hors de la racine, le dossier est relu sur le disque : c'est une tâche, qui s'annule. */
export const typesEtAges = (
  analyse: number,
  dossier: number,
  mesure: 'taille' | 'place',
): Promise<RepartitionEspace> => invoke<RepartitionEspace>('types_et_ages', { analyse, dossier, mesure });
/** Les dossiers sont relus sur le disque : c'est une tâche, qui s'annule. */
export const chercherDansLEspace = (
  analyse: number,
  dossier: number,
  criteres: CriteresEspace,
): Promise<RecolteEspace> => invoke<RecolteEspace>('chercher_dans_l_espace', { analyse, dossier, criteres });

/** Un des fichiers identiques (appli/src/doublons.rs). */
export interface CopieEspace extends TrouvailleEspace {
  /** Pourquoi elle ne peut pas partir ; rien si elle le peut. */
  protegee: string | null;
}

/** Des fichiers identiques, octet pour octet. */
export interface GroupeEspace {
  /** Le SHA-256, en hexadécimal : unique parmi les groupes. */
  empreinte: string;
  /** Ce que pèse une copie. */
  poids: number;
  /** Ce qui se récupère en n'en gardant qu'une. */
  taille: number;
  place: number;
  /** Combien il y en a, montrées ou non. */
  nombre: number;
  /** La plus ancienne d'abord. */
  copies: CopieEspace[];
}

export interface DoublonsEspace {
  /** Ceux qui rendent le plus de place d'abord, dix mille copies au plus. */
  groupes: GroupeEspace[];
  /** Combien de groupes, montrés ou non, et ce qui s'y récupère en tout. */
  nombre: number;
  enTrop: number;
  taille: number;
  place: number;
  /** Les dossiers et les fichiers qui n'ont pas pu être lus. */
  illisibles: number;
  /** Les fichiers restés en ligne, jamais ouverts. */
  enLigne: number;
  /** Arrêtée avant la fin : rien n'est annoncé. */
  arretee: boolean;
}

/** Les fichiers sont lus sur le disque : c'est une tâche, qui s'annule. `tailleMin` en octets. */
export const chercherLesDoublons = (analyse: number, dossier: number, tailleMin: number): Promise<DoublonsEspace> =>
  invoke<DoublonsEspace>('chercher_les_doublons', { analyse, dossier, tailleMin });
/** Ceux de la dernière recherche, sans ce qui est parti depuis. */
export const doublonsDeLEspace = (analyse: number): Promise<DoublonsEspace | null> =>
  invoke<DoublonsEspace | null>('doublons_de_l_espace', { analyse });

/** Ce qui se met à la corbeille : un dossier par son numéro, un fichier par son nom dans ce dossier (appli/src/menage.rs). */
export type CibleMenage =
  | { readonly genre: 'dossier'; readonly id: number }
  | { readonly genre: 'fichier'; readonly id: number; readonly nom: string };

/** Un élément qui reste à sa place, et pourquoi. */
export interface ResteMenage {
  chemin: string;
  raison: string;
}

/** Ce qui partirait à la corbeille, à montrer avant de demander l'accord. */
export interface ApercuMenage {
  /** À renvoyer pour donner l'accord ; il ne sert qu'une fois. */
  numero: number;
  /** Les plus lourds d'abord, cent au plus. */
  elements: { genre: 'dossier' | 'fichier'; chemin: string; taille: number; place: number }[];
  nombre: number;
  dossiers: number;
  fichiers: number;
  taille: number;
  place: number;
  /** Cochés, mais qui partent déjà avec un dossier coché. */
  compris: number;
  /** Ce qui ne partira pas, cent au plus, et combien en tout. */
  ecartes: ResteMenage[];
  nombreEcartes: number;
  /** Un dossier contient peut-être plus que ce qui est compté. */
  incomplet: boolean;
  /** Combien de ces fichiers ont une copie identique, qui reste. */
  doublons: number;
}

export interface PartiMenage {
  genre: 'dossier' | 'fichier';
  dossier: number;
  /** Le nom d'un fichier ; vide pour un dossier. */
  nom: string;
  chemin: string;
  /** Windows ne dit pas l'avoir gardé dans la corbeille. */
  perdu: boolean;
}

export interface BilanMenage {
  partis: PartiMenage[];
  taille: number;
  place: number;
  /** Ce qui est resté à sa place, cent au plus, et combien en tout. */
  restes: ResteMenage[];
  nombreRestes: number;
  annule: boolean;
  /** La racine de l'analyse, corrigée. */
  racine: LigneEspace;
}

/** Rien ne bouge : l'appli dit ce qui partirait. */
export const apercuDuMenage = (analyse: number, choisis: readonly CibleMenage[]): Promise<ApercuMenage> =>
  invoke<ApercuMenage>('apercu_du_menage', { analyse, choisis });
/** Met à la corbeille ce que cet aperçu a montré : c'est une tâche, qui s'annule entre deux lots. */
export const mettreALaCorbeille = (apercu: number): Promise<BilanMenage> =>
  invoke<BilanMenage>('mettre_a_la_corbeille', { apercu });
export const montrerDansLExplorateur = (analyse: number, dossier: number, fichier: string | null): Promise<void> =>
  invoke<void>('montrer_dans_l_explorateur', { analyse, dossier, fichier });