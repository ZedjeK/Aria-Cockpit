<!--
  L'anneau de l'espace disque : les huit éléments les plus lourds d'un dossier, puis le reste, avec leur liste. Un clic
  choisit, un second ouvre le dossier. Au clavier, tout passe par la liste.
-->
<script lang="ts">
  import { octetsLisibles } from 'aria-interface';
  import type { BlocEspace } from '../api';
  import { pourcentage, representeLeChoix, type Choix } from '../espace';
  import { parts, trace, type Part } from '../espace-carte';

  interface Props {
    racine: BlocEspace;
    choix: Choix | null;
    nomDe: (bloc: BlocEspace) => string;
    surChoix: (bloc: BlocEspace) => void;
    /** Montrer ce dossier à la place. */
    surOuvrir: (id: number) => void;
  }

  let { racine, choix, nomDe, surChoix, surOuvrir }: Props = $props();
  let survol = $state<string | null>(null);

  const liste = $derived(parts(racine));
  const montree = $derived(liste.find((p) => p.cle === survol));

  const estChoisie = (p: Part): boolean => p.bloc !== null && representeLeChoix(p.bloc, choix);
  const nom = (p: Part): string => (p.bloc ? nomDe(p.bloc) : p.nombre > 1 ? `${p.nombre} autres` : '1 autre');

  function cliquer(p: Part) {
    if (!p.bloc) return;
    if (p.bloc.genre === 'dossier' && p.bloc.ouvrable && estChoisie(p)) surOuvrir(p.bloc.id);
    else surChoix(p.bloc);
  }
</script>

<div class="anneau">
  <svg viewBox="-110 -110 220 220" aria-hidden="true">
    {#each liste as p (p.cle)}
      <!-- La liste d'à côté fait la même chose au clavier : l'anneau est caché aux lecteurs d'écran. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <path
        d={trace(p.debut, p.fin, survol === p.cle || estChoisie(p) ? 108 : 102, 64)}
        fill={p.teinte}
        class:inerte={!p.bloc}
        class:eteinte={survol !== null && survol !== p.cle}
        onpointerenter={() => (survol = p.cle)}
        onpointerleave={() => (survol = null)}
        onclick={() => cliquer(p)}
      />
    {/each}
    <text y="-2">{octetsLisibles(montree?.poids ?? racine.poids)}</text>
    <text y="16" class="petit">{montree ? pourcentage(montree.poids, racine.poids) : 'en tout'}</text>
  </svg>
  <ul>
    {#each liste as p (p.cle)}
      <li>
        <button
          type="button"
          class:choisie={estChoisie(p)}
          class:survolee={survol === p.cle}
          disabled={!p.bloc}
          aria-pressed={p.bloc ? estChoisie(p) : undefined}
          onpointerenter={() => (survol = p.cle)}
          onpointerleave={() => (survol = null)}
          onfocus={() => (survol = p.cle)}
          onblur={() => (survol = null)}
          onclick={() => cliquer(p)}
        >
          <i style:background={p.teinte} aria-hidden="true"></i>
          <span>{nom(p)}</span>
          <small>{octetsLisibles(p.poids)}</small>
          <small class="pct">{pourcentage(p.poids, racine.poids)}</small>
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .anneau {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 28px;
    min-height: 340px;
  }

  svg {
    flex: none;
    width: 300px;
    height: 300px;
  }

  path {
    stroke: var(--panneau);
    stroke-width: 2;
    cursor: pointer;
  }

  path.inerte {
    cursor: default;
  }

  path.eteinte {
    opacity: 0.45;
  }

  text {
    fill: var(--texte);
    font: 700 17px var(--police);
    text-anchor: middle;
  }

  text.petit {
    fill: var(--texte-2);
    font: 400 11px var(--police-code);
  }

  ul {
    flex: 1 1 320px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 30px;
    padding: 4px 8px;
    border: 0;
    background: none;
    color: var(--texte);
    font: 500 13px var(--police);
    text-align: left;
    cursor: pointer;
  }

  button:disabled {
    cursor: default;
  }

  button.survolee {
    background: color-mix(in srgb, var(--bleu) 16%, transparent);
  }

  button.choisie {
    box-shadow: inset 0 0 0 1px var(--cyan);
  }

  button:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: -2px;
  }

  i {
    flex: none;
    width: 10px;
    height: 10px;
  }

  span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    font: 400 12px var(--police-code);
    white-space: nowrap;
  }

  .pct {
    min-width: 64px;
    color: var(--texte-2);
    text-align: right;
  }
</style>
