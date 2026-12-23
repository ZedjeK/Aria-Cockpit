// L'analyse de l'espace disque, gardée d'une page à l'autre : elle continue quand on change de page.
import { choisirDossier, messageErreur } from 'aria-interface';
import {
  analyserLEspace,
  contenuDuDossier,
  derniereAnalyseDeLEspace,
  disquesDuPc,
  fichiersDuDossier,
  oublierLEspace,
  type BilanEspace,
  type DemandeEspace,
  type DisqueDuPc,
  type LigneEspace,
  type TriEspace,
} from './api';
import { aplatir, cleDuContenu, mesureDe, triSuivant } from './espace';

/** La clé du réglage, sous « appli » dans reglages.json. */
export const ANALYSE_A_L_OUVERTURE = 'espaceAnalyseALOuverture';

/** Coché tant que la personne ne l'a pas décoché. */
export function analyseALOuverture(valeur: unknown): boolean {
  return valeur !== false;
}

class Espace {
  disques = $state.raw<DisqueDuPc[] | null>(null);
  bilan = $state.raw<BilanEspace | null>(null);
  enCours = $state(false);
  erreur = $state('');
  /** L'analyse a été effacée pendant que la fenêtre était cachée. */
  oubliee = $state(false);
  tri = $state.raw<TriEspace>({ colonne: 'taille', inverse: false });
  private contenus = $state.raw<ReadonlyMap<string, readonly LigneEspace[]>>(new Map());
  private ouvertes = $state.raw<ReadonlySet<string>>(new Set());
  private dejaOuverte = false;

  readonly rangees = $derived(
    this.bilan ? aplatir(this.bilan.racine, this.contenus, this.ouvertes, mesureDe(this.tri)) : [],
  );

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
    if (this.enCours) return;
    this.enCours = true;
    this.erreur = '';
    this.oubliee = false;
    this.bilan = null;
    try {
      await this.montrer(await analyserLEspace(demande));
      this.disques = await disquesDuPc();
    } catch (e) {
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

  private async montrer(bilan: BilanEspace): Promise<void> {
    this.contenus = new Map();
    this.ouvertes = new Set();
    this.bilan = bilan;
    if (bilan.racine.ouvrable) await this.basculer(bilan.racine);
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
    this.tri = triSuivant(this.tri, colonne);
    await this.lire([...this.ouvertes]);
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
        try {
          const lignes = await (cle.startsWith('d')
            ? contenuDuDossier(bilan.numero, id, mesure, tri)
            : fichiersDuDossier(bilan.numero, id, mesure, tri));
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
    if (this.enCours || !this.bilan) return;
    this.bilan = null;
    this.contenus = new Map();
    this.ouvertes = new Set();
    this.oubliee = true;
    try {
      await oublierLEspace();
    } catch (e) {
      this.erreur = messageErreur(e);
    }
  }
}

export const espace = new Espace();