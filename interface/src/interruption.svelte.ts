// La proposition en attente après un assistant interrompu, partagée par la page « Réglage GPU » et la pastille GPU.
import { interruptionDeLAssistant, type Interrompu } from './api';

class Proposition {
  vue = $state<Interrompu | null>(null);

  /** Relit la proposition ; illisible, rien n'est proposé : Rust revérifie tout avant d'appliquer. */
  async lire(): Promise<void> {
    try {
      this.vue = await interruptionDeLAssistant();
    } catch {
      this.vue = null;
    }
  }
}

export const interruption = new Proposition();
