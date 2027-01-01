// L'analyse de l'espace disque, gardée d'une page à l'autre : elle continue quand on change de page.
import { choisirDossier, messageErreur } from 'aria-interface';
import {
  analyserLEspace,
  apercuDuMenage,
  carteDuDossier,
  chercherDansLEspace,
  chercherLesDoublons,
  contenuDuDossier,
  derniereAnalyseDeLEspace,
  disquesDuPc,
  doublonsDeLEspace,
  fichiersDuDossier,
  filDuDossier,
  mettreALaCorbeille,
  oublierLEspace,
  plusGrosFichiers,
  typesEtAges,
  type ApercuMenage,
  type BilanEspace,
  type BilanMenage,
  type BlocEspace,
  type DemandeEspace,
  type DisqueDuPc,
  type DoublonsEspace,
  type EtapeEspace,
  type GroupeEspace,
  type LigneEspace,
  type RecolteEspace,
  type RepartitionEspace,
  type TriEspace,
  type TrouvailleEspace,
} from './api';
import {
  AUCUNE_RECHERCHE,
  AUCUN_FILTRE,
  aOuvrirPour,
  aplatir,
  cheminLisible,
  choisiSous,
  choixDe,
  copiesGardees,
  cleDuContenu,
  dernierPresent,
  enOctets,
  estParti,
  estSurLaCarte,
  groupesParCle,
  lireLaRecherche,
  lireLaSaisie,
  memeChoix,
  mesureDe,
  preselectionner,
  recolteRestante,
  totalDesCoches,
  triSuivant,
  type Choix,
  type Coche,
  type Garder,
  type SaisieFiltres,
  type SaisieRecherche,
} from './espace';

/** La clé du réglage, sous « appli » dans reglages.json. */
export const ANALYSE_A_L_OUVERTURE = 'espaceAnalyseALOuverture';

/** Coché tant que la personne ne l'a pas décoché. */
export function analyseALOuverture(valeur: unknown): boolean {
  return valeur !== false;
}

/** La taille minimum proposée pour les doublons, en Mo : en dessous, beaucoup de lectures pour peu de place. */
const DOUBLONS_MIN = 1;

const DERNIERE_COPIE =
  'Une copie au moins reste toujours : le fichier que tu viens de cocher est la dernière. Décoche d’abord une autre copie.';

class Espace {
  disques = $state.raw<DisqueDuPc[] | null>(null);
  bilan = $state.raw<BilanEspace | null>(null);
  enCours = $state(false);
  erreur = $state('');
  /** L'analyse a été effacée pendant que la fenêtre était cachée. */
  oubliee = $state(false);
  tri = $state.raw<TriEspace>({ colonne: 'taille', inverse: false });
  /** Pour la prochaine analyse. */
  filtres = $state<SaisieFiltres>({ ...AUCUN_FILTRE });
  /** L'élément choisi, dans n'importe quelle vue, et les dossiers qui y mènent. */
  choix = $state.raw<Choix | null>(null);
  filDuChoix = $state.raw<readonly EtapeEspace[]>([]);
  /** Le dossier que la carte et l'anneau montrent. */
  carte = $state.raw<BlocEspace | null>(null);
  filDeLaCarte = $state.raw<readonly EtapeEspace[]>([]);
  gros = $state.raw<readonly TrouvailleEspace[] | null>(null);
  repartition = $state.raw<RepartitionEspace | null>(null);
  erreurRepartition = $state('');
  recherche = $state<SaisieRecherche>({ ...AUCUNE_RECHERCHE });
  /** Le dossier où chercher ; rien pour toute l'analyse. */
  chercherDans = $state.raw<EtapeEspace | null>(null);
  /** Les types de fichiers que l'analyse contient, les plus lourds d'abord ; rien tant qu'ils ne sont pas lus. */
  familles = $state.raw<readonly string[] | null>(null);
  /** Le résultat de la dernière recherche, et le dossier où elle a été faite. */
  recolte = $state.raw<(RecolteEspace & { dans: EtapeEspace | null }) | null>(null);
  rechercheEnCours = $state(false);
  erreurRecherche = $state('');
  /** La taille minimum des doublons à chercher, telle qu'elle se saisit. */
  doublonsMin = $state<{ nombre: number | null | undefined; unite: number }>({ nombre: DOUBLONS_MIN, unite: 1024 * 1024 });
  /** Le dossier où chercher des doublons ; rien pour toute l'analyse. */
  doublonsDans = $state.raw<EtapeEspace | null>(null);
  /** Les doublons de la dernière recherche, et le dossier où elle a été faite. */
  doublons = $state.raw<(DoublonsEspace & { dans: EtapeEspace | null }) | null>(null);
  doublonsEnCours = $state(false);
  erreurDesDoublons = $state('');
  /** Ce qui est coché pour la corbeille, dans toutes les vues, par sa clé. */
  coches = $state.raw<ReadonlyMap<string, Coche>>(new Map());
  apercuEnCours = $state(false);
  /** Ce qui partirait : la page le montre et attend l'accord. */
  apercu = $state.raw<ApercuMenage | null>(null);
  menageEnCours = $state(false);
  bilanDuMenage = $state.raw<BilanMenage | null>(null);
  erreurDuMenage = $state('');
  private contenus = $state.raw<ReadonlyMap<string, readonly LigneEspace[]>>(new Map());
  private ouvertes = $state.raw<ReadonlySet<string>>(new Set());
  private dejaOuverte = false;
  /** Ce que demande la dernière lecture de la répartition : une réponse plus ancienne est laissée. */
  private repartitionVoulue = '';

  readonly mesure = $derived(mesureDe(this.tri));

  readonly rangees = $derived(
    this.bilan ? aplatir(this.bilan.racine, this.contenus, this.ouvertes, this.mesure) : [],
  );

  private readonly groupes = $derived(groupesParCle(this.doublons?.groupes ?? []));

  readonly totalCoche = $derived(totalDesCoches(this.coches.values(), this.mesure));

  /** La page s'ouvre : les disques se relisent, et la première fois l'analyse de tout le PC part si elle est voulue. */
  async ouvrir(analyserAussitot: boolean): Promise<void> {
    const premiere = !this.dejaOuverte;
    this.dejaOuverte = true;
    try {
      this.disques = await disquesDuPc();
      if (!this.bilan && !this.enCours) {
        const gardee = await derniereAnalyseDeLEspace();
        if (gardee) await this.montrer(gardee);
      }
    } catch (e) {
      this.erreur = messageErreur(e);
      return;
    }
    if (premiere && analyserAussitot && !this.bilan) await this.analyser({ genre: 'pc' });
  }

  async analyser(demande: DemandeEspace): Promise<void> {
    if (this.enCours || this.menageEnCours) return;
    this.enCours = true;
    this.erreur = '';
    this.oubliee = false;
    this.vider();
    try {
      await this.montrer(await analyserLEspace(demande, lireLaSaisie(this.filtres)));
      this.disques = await disquesDuPc();
    } catch (e) {
      await this.reprendre();
      this.erreur = messageErreur(e);
    } finally {
      this.enCours = false;
    }
  }

  async analyserUnDossier(): Promise<void> {
    try {
      const chemin = await choisirDossier('Choisis le dossier à analyser');
      if (chemin !== null) await this.analyser({ genre: 'dossier', chemin });
    } catch (e) {
      this.erreur = messageErreur(e);
    }
  }

  /** Une demande refusée (un filtre faux, par exemple) n'a pas touché à l'analyse d'avant : elle revient. */
  private async reprendre(): Promise<void> {
    try {
      const gardee = await derniereAnalyseDeLEspace();
      if (gardee) await this.montrer(gardee);
    } catch {
      // L'erreur qui compte est celle de la demande, que l'appelant montre.
    }
  }

  private vider(): void {
    this.bilan = null;
    this.contenus = new Map();
    this.ouvertes = new Set();
    this.choix = null;
    this.filDuChoix = [];
    this.carte = null;
    this.filDeLaCarte = [];
    this.gros = null;
    this.repartition = null;
    this.erreurRepartition = '';
    this.chercherDans = null;
    this.familles = null;
    this.recolte = null;
    this.erreurRecherche = '';
    this.doublonsDans = null;
    this.doublons = null;
    this.erreurDesDoublons = '';
    this.coches = new Map();
    this.apercu = null;
    this.bilanDuMenage = null;
    this.erreurDuMenage = '';
  }

  private async montrer(bilan: BilanEspace): Promise<void> {
    this.vider();
    this.bilan = bilan;
    if (bilan.racine.ouvrable) await Promise.all([this.basculer(bilan.racine), this.voir(bilan.racine.id)]);
  }

  /** Montre un dossier sur la carte et sur l'anneau. */
  async voir(id: number): Promise<void> {
    const { bilan, mesure } = this;
    if (!bilan) return;
    try {
      const [carte, fil] = await Promise.all([
        carteDuDossier(bilan.numero, id, mesure),
        filDuDossier(bilan.numero, id),
      ]);
      if (this.bilan !== bilan || this.mesure !== mesure) return;
      this.carte = carte;
      this.filDeLaCarte = fil;
    } catch (e) {
      if (this.bilan === bilan) this.erreur = messageErreur(e);
    }
  }

  /** Choisit un élément dans une vue : le tableau s'ouvre jusqu'à lui, et la carte se place là où il se voit. */
  async choisir(choix: Choix | null): Promise<void> {
    const { bilan } = this;
    if (!bilan || !choix || memeChoix(choix, this.choix)) return;
    this.choix = choix;
    try {
      const fil = await filDuDossier(bilan.numero, choix.id);
      if (this.bilan !== bilan || this.choix !== choix) return;
      this.filDuChoix = fil;
      const cles = aOuvrirPour(choix, fil);
      this.ouvertes = new Set([...this.ouvertes, ...cles]);
      await this.lire(cles.filter((cle) => !this.contenus.has(cle)));
      if (this.choix !== choix) return;
      // Déjà lues, ces lignes peuvent l'avoir laissé dans le reste : elles se relisent avec lui.
      if (!this.rangees.some((r) => memeChoix(choixDe(r.ligne), choix))) await this.lire(cles);
      if (this.choix === choix && this.carte && !estSurLaCarte(this.carte, choix)) {
        await this.voir((choix.genre === 'dossier' ? fil.at(-2)?.id : choix.id) ?? 0);
      }
    } catch (e) {
      if (this.bilan === bilan) this.erreur = messageErreur(e);
    }
  }

  async lireLesGros(): Promise<void> {
    const { bilan } = this;
    if (!bilan || this.gros) return;
    try {
      const gros = await plusGrosFichiers(bilan.numero);
      if (this.bilan === bilan) this.gros = gros;
    } catch (e) {
      if (this.bilan === bilan) this.erreur = messageErreur(e);
    }
  }

  /** Lit les types et l'âge d'un dossier. Hors de la racine, il se relit sur le disque : une tâche qui s'annule. */
  async repartir(dossier: number, mesure: 'taille' | 'place'): Promise<void> {
    const { bilan } = this;
    if (!bilan) return;
    const voulue = `${bilan.numero}/${dossier}/${mesure}`;
    this.repartitionVoulue = voulue;
    this.repartition = null;
    this.erreurRepartition = '';
    try {
      const repartition = await typesEtAges(bilan.numero, dossier, mesure);
      if (this.repartitionVoulue === voulue) this.repartition = repartition;
    } catch (e) {
      if (this.repartitionVoulue === voulue) this.erreurRepartition = messageErreur(e);
    }
  }

  /** Les types à proposer dans la recherche : ceux de toute l'analyse, déjà relevés. */
  async lireLesFamilles(): Promise<void> {
    const { bilan } = this;
    if (!bilan || this.familles) return;
    try {
      const { familles } = await typesEtAges(bilan.numero, 0, 'taille');
      if (this.bilan === bilan) this.familles = familles.map((f) => f.nom);
    } catch (e) {
      if (this.bilan === bilan) this.erreurRecherche = messageErreur(e);
    }
  }

  async chercher(): Promise<void> {
    const { bilan, chercherDans: dans } = this;
    if (!bilan || this.rechercheEnCours) return;
    this.rechercheEnCours = true;
    this.erreurRecherche = '';
    this.recolte = null;
    try {
      const criteres = lireLaRecherche(this.recherche, this.familles ?? []);
      const recolte = await chercherDansLEspace(bilan.numero, dans?.id ?? 0, criteres);
      if (this.bilan === bilan) this.recolte = { ...recolte, dans };
    } catch (e) {
      if (this.bilan === bilan) this.erreurRecherche = messageErreur(e);
    } finally {
      this.rechercheEnCours = false;
    }
  }

  /** Cherche les fichiers identiques. Arrêtée, la recherche n'annonce rien. */
  async chercherDesDoublons(): Promise<void> {
    const { bilan, doublonsDans: dans, doublonsMin: min } = this;
    if (!bilan || this.doublonsEnCours) return;
    this.doublonsEnCours = true;
    this.erreurDesDoublons = '';
    this.doublons = null;
    try {
      const doublons = await chercherLesDoublons(bilan.numero, dans?.id ?? 0, enOctets(min.nombre, min.unite));
      if (this.bilan === bilan) this.doublons = { ...doublons, dans };
    } catch (e) {
      if (this.bilan === bilan) this.erreurDesDoublons = messageErreur(e);
    } finally {
      this.doublonsEnCours = false;
    }
  }

  /** Coche toutes les copies sauf celles à garder. */
  garderDansChaqueGroupe(garder: Garder): void {
    this.coches = preselectionner(this.doublons?.groupes ?? [], this.coches, garder);
    this.erreurDuMenage = '';
  }

  /**
   * Coche ou décoche ces éléments pour la corbeille. Rien ne bouge sur le disque. La dernière copie d'un doublon connu
   * ne se coche dans aucune vue ; Rust le vérifie aussi.
   */
  cocher(elements: readonly Coche[], oui: boolean): void {
    const coches = new Map(this.coches);
    // Compté une fois par groupe : il peut avoir des milliers de copies.
    const gardees = new Map<GroupeEspace, number>();
    let refusee = false;
    for (const e of elements) {
      if (!oui) {
        coches.delete(e.cle);
        continue;
      }
      const groupe = coches.has(e.cle) ? undefined : this.groupes.get(e.cle);
      if (groupe) {
        const reste = (gardees.get(groupe) ?? copiesGardees(groupe, coches)) - 1;
        if (reste < 1) {
          refusee = true;
          continue;
        }
        gardees.set(groupe, reste);
      }
      coches.set(e.cle, e);
    }
    this.coches = coches;
    this.erreurDuMenage = refusee ? DERNIERE_COPIE : '';
  }

  toutDecocher(): void {
    this.coches = new Map();
    this.erreurDuMenage = '';
  }

  /** Demande ce qui partirait, pour le montrer avant l'accord. */
  async preparerLeMenage(): Promise<void> {
    const { bilan } = this;
    if (!bilan || this.apercuEnCours || this.menageEnCours || this.coches.size === 0) return;
    this.apercuEnCours = true;
    this.erreurDuMenage = '';
    this.bilanDuMenage = null;
    try {
      const apercu = await apercuDuMenage(
        bilan.numero,
        [...this.coches.values()].map((c) => c.cible),
      );
      if (this.bilan === bilan) this.apercu = apercu;
    } catch (e) {
      if (this.bilan === bilan) this.erreurDuMenage = messageErreur(e);
    } finally {
      this.apercuEnCours = false;
    }
  }

  /** L'accord est donné : ce que l'aperçu a montré part, et toutes les vues suivent. */
  async mettreALaCorbeille(): Promise<void> {
    const { apercu } = this;
    if (!apercu || this.menageEnCours) return;
    this.apercu = null;
    this.menageEnCours = true;
    try {
      const fait = await mettreALaCorbeille(apercu.numero);
      this.bilanDuMenage = fait;
      // Ce qui est parti l'est : une vue qui ne se relit pas est un autre ennui, dit en haut de la page.
      await this.corriger(fait).catch((e: unknown) => (this.erreur = messageErreur(e)));
    } catch (e) {
      this.erreurDuMenage = messageErreur(e);
    } finally {
      this.menageEnCours = false;
    }
  }

  /** Retire de toutes les vues ce qui est parti, sans relancer l'analyse. */
  private async corriger(fait: BilanMenage): Promise<void> {
    if (!this.bilan) return;
    const parti = estParti(fait.partis);
    // Annulé, ce qui n'est pas parti reste coché ; sinon le bilan dit déjà pourquoi c'est resté.
    this.coches = new Map(fait.annule ? [...this.coches].filter(([, c]) => !parti(c.chemin)) : []);
    if (fait.partis.length === 0) return;
    const ouvertes = this.rangees.filter((r) => r.ouverte && !parti(r.chemin)).map((r) => cleDuContenu(r.ligne));
    const surLaCarte = dernierPresent(this.filDeLaCarte, parti);
    if (this.choix && parti(cheminLisible(this.filDuChoix, this.choix.nom))) {
      this.choix = null;
      this.filDuChoix = [];
    }
    this.gros = null;
    this.repartition = null;
    this.familles = null;
    if (this.recolte) this.recolte = recolteRestante(this.recolte, parti);
    const { doublons } = this;
    const bilan = { ...this.bilan, racine: fait.racine };
    this.bilan = bilan;
    this.ouvertes = new Set(ouvertes);
    this.contenus = new Map([...this.contenus].filter(([cle]) => this.ouvertes.has(cle)));
    await Promise.all([
      this.lire(ouvertes),
      this.voir(surLaCarte?.id ?? 0),
      this.garderOuChercher(bilan, 'chercherDans'),
      this.garderOuChercher(bilan, 'doublonsDans'),
      this.relireLesDoublons(bilan, doublons),
    ]);
  }

  /** Les groupes sans ce qui est parti. Illisibles, ils s'effacent : montrer une copie partie tromperait. */
  private async relireLesDoublons(bilan: BilanEspace, avant: Espace['doublons']): Promise<void> {
    if (!avant || avant.arretee) return;
    this.doublons = null;
    const restants = await doublonsDeLEspace(bilan.numero);
    if (this.bilan === bilan && restants) this.doublons = { ...restants, dans: avant.dans };
  }

  /** Le dossier où chercher est peut-être parti, avec celui qui le contenait. */
  private async garderOuChercher(bilan: BilanEspace, ou: 'chercherDans' | 'doublonsDans'): Promise<void> {
    const dans = this[ou];
    if (!dans) return;
    try {
      await filDuDossier(bilan.numero, dans.id);
    } catch {
      if (this[ou] === dans) this[ou] = null;
    }
  }

  /** Ouvre ou referme une ligne. */
  async basculer(ligne: LigneEspace): Promise<void> {
    const cle = cleDuContenu(ligne);
    const ouvertes = new Set(this.ouvertes);
    if (ouvertes.delete(cle)) {
      this.ouvertes = ouvertes;
      return;
    }
    this.ouvertes = ouvertes.add(cle);
    await this.lire([cle]);
  }

  async trier(colonne: TriEspace['colonne']): Promise<void> {
    await this.changerDeTri(triSuivant(this.tri, colonne));
  }

  private async changerDeTri(tri: TriEspace): Promise<void> {
    const avant = this.mesure;
    this.tri = tri;
    // Un dossier refermé garderait des lignes rangées dans l'ancien ordre : il se relira quand on le rouvrira.
    this.contenus = new Map([...this.contenus].filter(([cle]) => this.ouvertes.has(cle)));
    const lectures = [this.lire([...this.ouvertes])];
    if (this.mesure !== avant && this.carte) lectures.push(this.voir(this.carte.id));
    await Promise.all(lectures);
  }

  /** Lit ce que contiennent ces lignes. Une réponse arrivée après une autre analyse ou un autre tri est laissée. */
  private async lire(cles: readonly string[]): Promise<void> {
    const { bilan, tri } = this;
    if (!bilan) return;
    this.erreur = '';
    const mesure = mesureDe(tri);
    await Promise.all(
      cles.map(async (cle) => {
        const id = Number(cle.slice(1));
        const choisi = choisiSous(cle, this.choix, this.filDuChoix);
        try {
          const lignes = await (cle.startsWith('d')
            ? contenuDuDossier(bilan.numero, id, mesure, tri, choisi.dossier)
            : fichiersDuDossier(bilan.numero, id, mesure, tri, choisi.fichier));
          if (this.bilan === bilan && this.tri === tri) this.contenus = new Map(this.contenus).set(cle, lignes);
        } catch (e) {
          if (this.bilan !== bilan) return;
          this.erreur = messageErreur(e);
          const ouvertes = new Set(this.ouvertes);
          ouvertes.delete(cle);
          this.ouvertes = ouvertes;
        }
      }),
    );
  }

  /** Rend la mémoire de l'analyse. */
  async oublier(): Promise<void> {
    if (this.enCours || this.rechercheEnCours || this.doublonsEnCours || this.menageEnCours || !this.bilan) return;
    this.vider();
    this.oubliee = true;
    try {
      await oublierLEspace();
    } catch (e) {
      this.erreur = messageErreur(e);
    }
  }
}

export const espace = new Espace();