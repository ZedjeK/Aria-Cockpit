<!--
  La carte de l'espace disque : chaque rectangle a une surface proportionnelle à ce qu'il pèse. Un clic choisit, un
  second ouvre le dossier sur toute la carte. Au clavier : les flèches passent d'un rectangle à l'autre, Entrée choisit
  puis ouvre, Retour arrière remonte.
-->
<script lang="ts">
  import { octetsLisibles } from 'aria-interface';
  import type { BlocEspace, EtapeEspace } from '../api';
  import { representeLeChoix, type Choix } from '../espace';
  import { disposer } from '../espace-carte';

  interface Props {
    racine: BlocEspace;
    choix: Choix | null;
    /** Les dossiers qui mènent à l'élément choisi : trop petit pour la carte, c'est le plus proche qui se montre. */
    filDuChoix: readonly EtapeEspace[];
    nomDe: (bloc: BlocEspace) => string;
    surChoix: (bloc: BlocEspace) => void;
    /** Montrer ce dossier sur toute la carte. */
    surOuvrir: (id: number) => void;
    surRemonter: () => void;
    /** L'élément sous la souris ou sous le focus. */
    surSurvol: (bloc: BlocEspace | null) => void;
  }

  let { racine, choix, filDuChoix, nomDe, surChoix, surOuvrir, surRemonter, surSurvol }: Props = $props();
  let largeur = $state(0);
  let hauteur = $state(0);
  let zone = $state<HTMLDivElement>();
  let arret = $state(0);

  const tuiles = $derived(disposer(racine, largeur, hauteur));
  const choisie = $derived.by(() => {
    const exacte = tuiles.findIndex((t) => representeLeChoix(t.bloc, choix));
    if (exacte >= 0 || choix === null) return exacte;
    const parents = new Set(filDuChoix.map((e) => e.id));
    return tuiles.findLastIndex((t) => t.bloc.genre === 'dossier' && parents.has(t.bloc.id));
  });
  /** Le seul arrêt de Tab. */
  const premier = $derived(Math.min(arret, Math.max(0, tuiles.length - 1)));

  function cliquer(bloc: BlocEspace, rang: number) {
    arret = rang;
    if (bloc.genre === 'reste') return;
    if (bloc.genre === 'dossier' && bloc.ouvrable && representeLeChoix(bloc, choix)) surOuvrir(bloc.id);
    else surChoix(bloc);
  }

  function touche(e: KeyboardEvent) {
    if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    if (e.key === 'Backspace') {
      e.preventDefault();
      surRemonter();
      return;
    }
    const cibles: Partial<Record<string, number>> = {
      ArrowRight: premier + 1,
      ArrowDown: premier + 1,
      ArrowLeft: premier - 1,
      ArrowUp: premier - 1,
      Home: 0,
      End: tuiles.length - 1,
    };
    const cible = cibles[e.key];
    if (cible === undefined) return;
    e.preventDefault();
    arret = Math.max(0, Math.min(tuiles.length - 1, cible));
    zone?.querySelectorAll('button')[arret]?.focus();
  }
</script>

<div class="cadre" bind:clientWidth={largeur} bind:clientHeight={hauteur}>
  <!-- svelte-ignore a11y_no_static_element_interactions : les touches viennent des rectangles, tous des boutons. -->
  <div bind:this={zone} onkeydown={touche} onpointerleave={() => surSurvol(null)}>
    {#each tuiles as t, i (t.cle)}
      <button
        type="button"
        class:ouverte={t.ouverte}
        class:choisie={i === choisie}
        class:inerte={t.bloc.genre === 'reste'}
        style:left="{t.x}px"
        style:top="{t.y}px"
        style:width="{t.l}px"
        style:height="{t.h}px"
        style:--teinte={t.teinte}
        tabindex={i === premier ? 0 : -1}
        aria-label="{nomDe(t.bloc)}, {octetsLisibles(t.bloc.poids)}"
        aria-pressed={i === choisie}
        onclick={() => cliquer(t.bloc, i)}
        onpointerenter={() => surSurvol(t.bloc)}
        onfocus={() => surSurvol(t.bloc)}
        onblur={() => surSurvol(null)}
      >
        {#if t.l > 34 && t.h > 16}
          <span>{nomDe(t.bloc)}</span>
          {#if !t.ouverte && t.l > 60 && t.h > 36}<small>{octetsLisibles(t.bloc.poids)}</small>{/if}
        {/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .cadre {
    position: relative;
    height: 340px;
    overflow: hidden;
  }

  button {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    overflow: hidden;
    padding: 1px 5px;
    /* Le trait de la couleur du fond sépare deux rectangles voisins. */
    border: 1px solid var(--panneau);
    background: color-mix(in srgb, var(--teinte) 34%, var(--panneau));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--teinte) 60%, transparent);
    color: var(--texte);
    font: 500 11px var(--police);
    text-align: left;
    cursor: pointer;
  }

  button.ouverte {
    background: color-mix(in srgb, var(--teinte) 14%, var(--panneau));
  }

  button.inerte {
    cursor: default;
  }

  button:not(.inerte):hover {
    box-shadow: inset 0 0 0 1px var(--teinte);
  }

  button.choisie {
    box-shadow: inset 0 0 0 2px var(--cyan);
  }

  button:focus-visible {
    z-index: 1;
    outline: 2px solid var(--ambre);
    outline-offset: -2px;
  }

  span,
  small {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    font: 400 11px var(--police-code);
  }
</style>
