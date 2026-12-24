<!--
  L'écran « en cours » : tant qu'une analyse ou une autre opération longue tourne, toute l'appli s'assombrit derrière
  une carte qui dit ce qui se fait. « Continuer en arrière-plan », ou Échap, rend l'appli sans rien arrêter.
  Ce n'est pas un dialogue modal du navigateur : un dialogue du socle déjà ouvert (l'assistant du premier lancement)
  doit rester devant. C'est l'appli qui rend la page inerte pendant ce temps.
-->
<script lang="ts">
  import {
    annulerTache,
    Bouton,
    messageErreur,
    repeterVisible,
    segmentsRemplis,
    visibilite,
    type Avancement,
  } from 'aria-interface';
  import { onMount } from 'svelte';
  import { ANNULABLES, assurance, dureeLisible } from '../en-cours';
  import { enCours } from '../en-cours.svelte';

  interface Props {
    tache: Avancement;
  }

  let { tache }: Props = $props();

  const SEGMENTS = 24;
  const indices = Array.from({ length: SEGMENTS }, (_, i) => i);
  const idTitre = $props.id();

  let carte = $state<HTMLElement | null>(null);
  let maintenant = $state(Date.now());
  /** L'opération que la personne a demandé d'annuler : une autre peut suivre dans le même écran. */
  let annulee = $state<number | null>(null);
  let erreur = $state('');
  /** Une zone annoncée ne dit que ses changements : posée vide, elle reçoit son texte juste après. */
  let posee = $state(false);

  const pourcent = $derived(tache.progression === null ? null : Math.round(tache.progression * 100));
  const remplis = $derived(segmentsRemplis(tache.progression, SEGMENTS));
  const duree = $derived(dureeLisible(maintenant - enCours.debut(tache.id)));
  const demandee = $derived(annulee === tache.id);
  const detail = $derived(demandee ? 'Annulation demandée…' : tache.detail || 'en cours');

  onMount(() => {
    // Un dialogue du socle ouvert par-dessus garde le focus.
    if (!document.querySelector('dialog[open]')) carte?.focus();
    const minuterie = setTimeout(() => (posee = true), 100);
    const arreter = repeterVisible(() => (maintenant = Date.now()), 1000);
    return () => {
      clearTimeout(minuterie);
      arreter();
      // La page redevient active au même moment : le focus attend qu'elle le soit.
      requestAnimationFrame(() => enCours.rendreLeFocus());
    };
  });

  async function annuler() {
    const { id } = tache;
    annulee = id;
    erreur = '';
    try {
      await annulerTache(id);
    } catch (e) {
      annulee = null;
      erreur = messageErreur(e);
    }
  }

  function touche(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.repeat || document.querySelector('dialog[open]')) return;
    e.preventDefault();
    enCours.mettreEnArrierePlan();
  }
</script>

<svelte:window onkeydown={touche} />

<div class="ecran" class:anime={visibilite.visible}>
  <!-- La fenêtre se déplace encore par sa bande du haut. -->
  <div class="bande" data-tauri-drag-region></div>
  <div class="carte" role="dialog" aria-modal="true" aria-labelledby={idTitre} tabindex="-1" bind:this={carte}>
    <div class="dedans">
      <p class="annonce" role="status">{posee ? `${tache.libelle} : en cours.` : ''}</p>
      <div class="tete">
        <svg class="roue" viewBox="0 0 46 46" aria-hidden="true">
          <circle cx="23" cy="23" r="19" />
          <circle class="arc" cx="23" cy="23" r="19" pathLength="100" />
        </svg>
        <div class="noms">
          <h2 id={idTitre}>{tache.libelle}</h2>
          <p>{assurance(tache.libelle)}</p>
        </div>
        <span class="chiffre">{pourcent === null ? duree : `${pourcent} %`}</span>
      </div>
      <div
        class="segments"
        class:inconnue={pourcent === null}
        role="progressbar"
        aria-label={tache.libelle}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={pourcent ?? undefined}
      >
        {#each indices as i (i)}
          <i class:plein={i < remplis} style:--rang={i}></i>
        {/each}
      </div>
      <p class="detail code">{detail}{pourcent === null ? '' : ` · depuis ${duree}`}</p>
      {#if erreur}<p class="refus" role="alert">{erreur}</p>{/if}
      <div class="pied">
        {#if ANNULABLES.includes(tache.libelle)}
          <Bouton genre="discret" desactive={demandee} onclick={() => void annuler()}>Annuler</Bouton>
        {/if}
        <Bouton onclick={() => enCours.mettreEnArrierePlan()}>Continuer en arrière-plan</Bouton>
      </div>
    </div>
  </div>
</div>

<style>
  .ecran {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    padding: 24px;
    background: color-mix(in srgb, var(--fond) 72%, transparent);
    animation: parait 0.2s ease-out;
  }

  /* En douceur : une opération finie juste après ne fait pas un éclair. */
  @keyframes parait {
    from {
      opacity: 0;
    }
  }

  .bande {
    position: absolute;
    inset: 0 0 auto;
    height: 44px;
  }

  .carte {
    --coins: polygon(
      var(--coupe) 0,
      100% 0,
      100% calc(100% - var(--coupe)),
      calc(100% - var(--coupe)) 100%,
      0 100%,
      0 var(--coupe)
    );
    width: min(560px, 100%);
    padding: 1px;
    clip-path: var(--coins);
    background: var(--cyan);
    outline: none;
  }

  .dedans {
    padding: 28px;
    clip-path: var(--coins);
    background: var(--panneau);
  }

  /* Lue, pas montrée. */
  .annonce {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .tete {
    display: flex;
    align-items: center;
    gap: 18px;
  }

  .roue {
    flex: none;
    width: 46px;
    height: 46px;
  }

  .roue circle {
    fill: none;
    stroke: var(--ligne);
    stroke-width: 5;
  }

  .roue .arc {
    stroke: var(--orange);
    stroke-dasharray: 25 75;
    transform-origin: center;
  }

  .anime .arc {
    animation: tourne 1.6s linear infinite;
  }

  @keyframes tourne {
    to {
      transform: rotate(360deg);
    }
  }

  .noms {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    color: var(--cyan);
    font-size: 20px;
    font-weight: 600;
    line-height: 1.3;
  }

  .noms p,
  .detail {
    margin: 2px 0 0;
    color: var(--texte-2);
    font-size: 13px;
  }

  /* Des chiffres de même largeur : rien ne bouge quand ils changent. */
  .chiffre {
    font-size: 24px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .segments {
    display: flex;
    gap: 3px;
    margin: 22px 0 12px;
  }

  .segments i {
    flex: 1;
    height: 12px;
    background: var(--ligne);
  }

  .segments i.plein {
    background: var(--cyan);
  }

  /* Durée inconnue : une vague passe d'un segment à l'autre. */
  .segments.inconnue i {
    position: relative;
  }

  .segments.inconnue i::after {
    content: '';
    position: absolute;
    inset: 0;
    background: var(--cyan);
    opacity: 0;
  }

  .anime .segments.inconnue i::after {
    /* Un départ négatif : la vague est déjà en route, aucun segment n'attend son tour allumé. */
    animation: vague 2.4s linear calc(var(--rang) * 0.1s - 2.4s) infinite;
  }

  @keyframes vague {
    0% {
      opacity: 1;
    }
    25%,
    100% {
      opacity: 0;
    }
  }

  /* Un détail long ne fait pas sauter la carte d'une ligne à l'autre. */
  .detail {
    min-height: 1.5em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .refus {
    margin: 8px 0 0;
    color: var(--rouge);
  }

  .pied {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 12px;
    margin-top: 22px;
  }
</style>
