// L'écran « en cours » : quand il paraît, quelle opération il montre, et quand il se retire.
import { taches } from 'aria-interface';
import { untrack } from 'svelte';
import { tacheAMontrer } from './en-cours';

/** Une opération plus courte ne montre rien : l'écran ne ferait que clignoter. */
const AVANT_DE_PARAITRE = 300;
/** Paru, il reste au moins ce temps-là. */
const AU_MOINS = 700;
/** Une opération en suit souvent une autre : il attend un peu avant de se retirer. */
const AVANT_DE_PARTIR = 250;

class EnCours {
  /** L'opération montrée ; rien quand l'écran n'est pas là. */
  private montree = $state<number | null>(null);
  private enArrierePlan = $state.raw<ReadonlySet<number>>(new Set());
  private readonly voulue = $derived(tacheAMontrer(taches, this.enArrierePlan)?.id ?? null);
  private paruA = 0;
  /** Ce qui avait le focus avant l'écran. */
  private origine: Element | null = null;

  readonly tache = $derived(this.montree === null ? undefined : taches[this.montree]);
  /** Depuis quand l'opération montrée tourne, à l'horloge de la fenêtre. */
  depuis = $state(0);

  private montrer(id: number | null): void {
    if (this.montree === null && id !== null) {
      this.paruA = Date.now();
      this.origine = document.activeElement;
    }
    this.montree = id;
  }

  /** À appeler dans un effet : suit les opérations du cœur. */
  suivre(): (() => void) | undefined {
    const voulue = this.voulue;
    const montree = untrack(() => this.montree);
    if (voulue === montree) return undefined;
    if (voulue !== null) this.depuis = Date.now();
    if (voulue !== null && montree !== null) {
      this.montrer(voulue);
      return undefined;
    }
    const attente =
      voulue === null ? Math.max(AVANT_DE_PARTIR, this.paruA + AU_MOINS - Date.now()) : AVANT_DE_PARAITRE;
    const minuterie = setTimeout(() => this.montrer(voulue), attente);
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
