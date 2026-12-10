// La dernière analyse du PC, partagée par les pages qui la montrent.
import { messageErreur } from 'aria-interface';
import { analyserPc, type Analyse } from './api';

class Etat {
  analyse = $state<Analyse | null>(null);
  enCours = $state(false);

  /** « 14:32 », ou rien tant qu'aucune analyse n'est faite. */
  heure = $derived(
    this.analyse
      ? new Date(this.analyse.quand).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })
      : '',
  );

  async analyser(relancer: boolean, signaler: (texte: string, erreur?: boolean) => void): Promise<void> {
    if (this.enCours) return;
    this.enCours = true;
    try {
      this.analyse = await analyserPc(relancer);
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      this.enCours = false;
    }
  }
}

export const etat = new Etat();
