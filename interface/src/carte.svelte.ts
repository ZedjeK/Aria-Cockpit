// Les mesures en direct de la carte graphique, relevées chaque seconde tant que la fenêtre est visible.
import { mesurerLaCarte, type Mesure } from './api';

class Carte {
  mesures = $state<Mesure[]>([]);

  /** « 54 °C · 142 W », ou rien sans carte lue. */
  resume = $derived(
    this.mesures
      .filter((m) => m.cle === 'temp' || m.cle === 'puissance')
      .map((m) => `${m.valeur} ${m.unite}`)
      .join(' · '),
  );

  /** Lance les relevés ; rend de quoi les arrêter. */
  suivre(): () => void {
    let enCours = false;
    const relever = async () => {
      if (enCours || document.hidden) return;
      enCours = true;
      try {
        this.mesures = await mesurerLaCarte();
      } catch {
        // Un relevé manqué laisse la place au suivant.
        this.mesures = [];
      } finally {
        enCours = false;
      }
    };
    void relever();
    const minuterie = window.setInterval(relever, 1000);
    return () => window.clearInterval(minuterie);
  }
}

export const carte = new Carte();
