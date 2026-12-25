// Le dernier test du banc d'essai : gardé hors de la page, qu'on peut quitter pendant qu'il tourne.
import { messageErreur } from 'aria-interface';
import { testerLeBanc, type EssaiDuBanc } from './api';

class Etat {
  bilan = $state.raw<EssaiDuBanc | null>(null);
  enCours = $state(false);
  erreur = $state('');

  async tester(): Promise<void> {
    if (this.enCours) return;
    this.enCours = true;
    this.erreur = '';
    this.bilan = null;
    try {
      this.bilan = await testerLeBanc();
    } catch (e) {
      this.erreur = messageErreur(e);
    } finally {
      this.enCours = false;
    }
  }
}

export const essai = new Etat();
