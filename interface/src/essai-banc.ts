// Ce que la page montre du test du banc d'essai : Rust juge, elle choisit seulement la présentation.
import type { EssaiDuBanc, LigneEssai } from './api';
import type { Ton } from './composants/Bulle.svelte';

/** La bulle du bilan : son ton, et le mot qui le dit sans la couleur. */
export function presentation(conclusion: EssaiDuBanc['conclusion']): { ton: Ton; genre: string } {
  switch (conclusion) {
    case 'reussi':
      return { ton: 'succes', genre: 'Réussi' };
    case 'aSurveiller':
      return { ton: 'alerte', genre: 'À surveiller' };
    case 'arrete':
      return { ton: 'info', genre: 'Arrêté' };
    case 'carte':
    case 'pilote':
    case 'banc':
      return { ton: 'erreur', genre: 'Problème trouvé' };
  }
}

/** La couleur du verdict d'un contrôle ; son libellé le dit déjà en toutes lettres. */
export function tonDuVerdict(verdict: LigneEssai['verdict']): 'bon' | 'neutre' | 'refus' {
  if (verdict === 'reussi') return 'bon';
  return verdict === 'nonTeste' ? 'neutre' : 'refus';
}
