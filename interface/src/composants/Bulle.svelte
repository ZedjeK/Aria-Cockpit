<!--
  Bulle d'information de l'assistant, façon cockpit : coins coupés, un genre (une icône et un mot, jamais la couleur
  seule), un titre, des cases « libellé, valeur » et ce qu'on y ajoute.
-->
<script lang="ts" module>
  export type Ton = 'info' | 'cours' | 'question' | 'alerte' | 'erreur' | 'succes' | 'mesure' | 'liste';

  export interface Case {
    libelle: string;
    valeur: string;
    unite?: string;
    note?: string;
    /** La case prend toute la largeur. */
    large?: boolean;
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    ton: Ton;
    genre: string;
    code?: string;
    titre?: string;
    /** Le titre est annoncé par les lecteurs d'écran quand il change. */
    annonce?: boolean;
    cases?: Case[];
    children?: Snippet;
  }

  let { ton, genre, code, titre, annonce = false, cases = [], children }: Props = $props();

  const TRIANGLE = 'M12 4 2.5 20h19L12 4zM12 10v4M12 17h.01';
  const ICONES: Record<Ton, string> = {
    info: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M12 11v5M12 8h.01',
    cours: 'M3 12h4l2.5 7 5-14 2.5 7h4',
    question: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M9.5 9.5a2.5 2.5 0 1 1 3.6 2.2c-.7.4-1.1 1-1.1 1.8M12 17h.01',
    alerte: TRIANGLE,
    erreur: TRIANGLE,
    succes: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M8 12.5l2.8 2.8 5.7-5.8',
    mesure: 'M12 5a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 9v4l2.5 2M9 2h6',
    liste: 'M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01',
  };
</script>

<section class="bulle {ton}" aria-label={genre}>
  <div class="dedans">
    <div class="tete">
      <svg aria-hidden="true" viewBox="0 0 24 24"><path d={ICONES[ton]} /></svg>
      <span class="genre">{genre}</span>
      <span class="trait"></span>
      {#if code}<span class="code">{code}</span>{/if}
    </div>
    {#if titre}<h3 role={annonce ? 'status' : undefined}>{titre}</h3>{/if}
    {#if cases.length > 0}
      <dl>
        {#each cases as c (c.libelle)}
          <div class:large={c.large}>
            <dt>{c.libelle}</dt>
            <dd>{c.valeur}{#if c.unite}<small>{c.unite}</small>{/if}</dd>
            {#if c.note}<dd class="note">{c.note}</dd>{/if}
          </div>
        {/each}
      </dl>
    {/if}
    {@render children?.()}
  </div>
</section>

<style>
  .bulle {
    --ton: var(--texte-2);
    --encre: var(--ton);
    --coins: polygon(
      var(--coupe) 0,
      100% 0,
      100% calc(100% - var(--coupe)),
      calc(100% - var(--coupe)) 100%,
      0 100%,
      0 var(--coupe)
    );
    position: relative;
    z-index: 1;
    display: flex;
    padding: 1px;
    clip-path: var(--coins);
    background: var(--ton);
  }

  .cours {
    --ton: var(--bleu);
  }

  .question {
    --ton: var(--ambre);
  }

  .alerte {
    --ton: var(--orange);
  }

  .erreur {
    --ton: var(--rouge);
  }

  .succes,
  .mesure {
    --ton: var(--cyan);
  }

  /* Le tableau : un liseré discret, mais un titre qui reste lisible. */
  .liste {
    --ton: color-mix(in srgb, var(--bleu) 40%, var(--ligne));
    --encre: var(--texte-2);
  }

  .dedans {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding: 14px 20px 16px;
    clip-path: var(--coins);
    background: var(--panneau);
  }

  .tete {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  svg {
    flex: none;
    width: 18px;
    height: 18px;
    fill: none;
    stroke: var(--encre);
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .genre {
    color: var(--encre);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }

  .trait {
    flex: 1;
    height: 1px;
    background: var(--ligne);
  }

  .code {
    color: var(--texte-2);
    font: 400 11px var(--police-code);
    text-transform: uppercase;
  }

  h3 {
    margin: 0;
    font-size: 19px;
    line-height: 1.3;
  }

  dl {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    margin: 0;
  }

  dl div {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 12px;
    background: var(--fond);
  }

  .large {
    grid-column: 1 / -1;
  }

  dt {
    color: var(--texte-2);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  dd {
    margin: 0;
    font: 600 13px var(--police-code);
    overflow-wrap: anywhere;
  }

  dd small {
    margin-left: 4px;
    font-size: 12px;
    font-weight: 400;
  }

  dd.note {
    color: var(--texte-2);
    font-weight: 400;
    font-size: 11px;
  }

  /* Sur un grand écran, tout se lit depuis le fauteuil. */
  @media (min-width: 1800px) {
    h3 {
      font-size: 26px;
    }

    dd {
      font-size: 16px;
    }
  }
</style>
