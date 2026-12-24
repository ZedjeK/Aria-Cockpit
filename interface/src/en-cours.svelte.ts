// L'écran « en cours » : quand il paraît, quelle opération il montre, et quand il se retire.
import { taches } from 'aria-interface';
import { untrack } from 'svelte';
import { tacheAMontrer } from './en-cours';

/** Une opération plus courte ne montre rien : toute l'appli ne s'assombrit pas pour un instant. */
const AVANT_DE_PARAITRE = 1000;

class EnCours {
  /** L'opération montrée ; rien quand l'écran n'est pas là. */
  private montree = $state<number | null>(null);
  private enArrierePlan = $state.raw<ReadonlySet<number>>(new Set());
  private readonly voulue = $derived(tacheAMontrer(taches, this.enArrierePlan)?.id ?? null);
  /** Quand chaque opération s'est fait connaître, à l'horloge de la fenêtre. */
  private readonly debuts = new Map<number, number>();
  /** Ce qui avait le focus avant l'écran. */
  private origine: Element | null = null;

  /** Finie ou en échec, elle ne se montre plus : la page dit son résultat. */
  readonly tache = $derived.by(() => {
    const montree = this.montree === null ? undefined : taches[this.montree];
    return montree?.etape === 'en-cours' ? montree : undefined;
  });

  /** Depuis quand l'opération tourne. */
  debut(id: number): number {
    return this.debuts.get(id) ?? Date.now();
  }

  /** À appeler dans un effet : note l'heure de chaque opération qui commence, montrée ou non. */
  noter(): void {
    for (const { id, etape } of Object.values(taches)) {
      if (etape !== 'en-cours') this.debuts.delete(id);
      else if (!this.debuts.has(id)) this.debuts.set(id, Date.now());
    }
  }

  /** À appeler dans un effet, après `noter` : suit les opérations du cœur. */
  suivre(): (() => void) | undefined {
    const voulue = this.voulue;
    const montree = untrack(() => this.montree);
    if (voulue === montree) return undefined;
    // L'écran déjà là passe d'une opération à l'autre, ou s'en va aussitôt.
    if (voulue === null || montree !== null) {
      this.montree = voulue;
      return undefined;
    }
    const attente = Math.max(0, this.debut(voulue) + AVANT_DE_PARAITRE - Date.now());
    const minuterie = setTimeout(() => {
      this.origine = document.activeElement;
      this.montree = voulue;
    }, attente);
    return () => clearTimeout(minuterie);
  }

  /** L'opération continue, l'appli est rendue. */
  mettreEnArrierePlan(): void {
    if (this.montree === null) return;
    this.enArrierePlan = new Set([...this.enArrierePlan, this.montree]);
    this.montree = null;
  }

  /** Rend le focus d'où il venait, une fois la page de nouveau active. */
  rendreLeFocus(): void {
    if (this.origine instanceof HTMLElement && this.origine.isConnected) this.origine.focus();
    this.origine = null;
  }
}

export const enCours = new EnCours();
