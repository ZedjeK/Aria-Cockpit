<!--
  « Restauration » : les sauvegardes faites avant chaque modification, et ce qu'on peut en remettre.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, messageErreur } from 'aria-interface';
  import BilanReglages from '../Bilan.svelte';
  import {
    creerUnPointDeRestauration,
    examinerLaSauvegarde,
    listerLesSauvegardes,
    restaurerLaSauvegarde,
    type Bilan,
    type Restaurable,
    type Sauvegarde,
  } from '../api';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

  let sauvegardes = $state<Sauvegarde[] | null>(null);
  let choisie = $state('');
  let entrees = $state<Restaurable[]>([]);
  let coches = $state<Record<string, boolean>>({});
  let enCours = $state(false);
  let confirmer = $state(false);
  let bilan = $state<Bilan | null>(null);

  const choisies = $derived(entrees.filter((e) => !e.impossible && coches[e.id]));

  async function lister() {
    try {
      sauvegardes = await listerLesSauvegardes();
    } catch (e) {
      signaler(messageErreur(e), true);
    }
  }

  async function examiner(nom: string) {
    choisie = nom;
    entrees = [];
    enCours = true;
    try {
      const lues = await examinerLaSauvegarde(nom);
      coches = Object.fromEntries(lues.map((e) => [e.id, !e.impossible]));
      entrees = lues;
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
  }

  async function restaurer() {
    confirmer = false;
    enCours = true;
    try {
      bilan = await restaurerLaSauvegarde(
        choisie,
        choisies.map((e) => e.id),
      );
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
    await lister();
    await examiner(choisie);
  }

  async function pointer() {
    enCours = true;
    try {
      signaler(await creerUnPointDeRestauration());
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
  }

  $effect(() => {
    if (sauvegardes === null) void lister();
  });
</script>

<h1>Restauration</h1>
<p class="sous-titre">Reviens aux valeurs d’avant une modification.</p>
<ASavoir>
  Une sauvegarde est créée avant chaque changement. Restaurer sauvegarde à son tour les valeurs actuelles : on peut
  toujours revenir en arrière.
</ASavoir>

{#if bilan}<BilanReglages {bilan} />{/if}

<Panneau titre="Sauvegardes">
  {#if sauvegardes === null}
    <p class="discret">Lecture…</p>
  {:else if sauvegardes.length === 0}
    <p class="discret">Aucune sauvegarde : rien n’a encore été modifié.</p>
  {:else}
    <ul>
      {#each sauvegardes as s (s.nom)}
        <li>
          <label>
            <input type="radio" name="sauvegarde" checked={choisie === s.nom} onchange={() => examiner(s.nom)} />
            <span class="nom"><strong>{s.quand}</strong><small>{s.motif} · {s.nombre} réglage(s)</small></span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}
</Panneau>

{#if choisie && entrees.length > 0}
  <Panneau titre="Réglages à restaurer" accentue>
    <ul>
      {#each entrees as e, i (`${e.id}-${i}`)}
        <li>
          <label>
            <input type="checkbox" bind:checked={coches[e.id]} disabled={!!e.impossible} />
            <span class="nom">{e.nom}<small>{e.impossible ?? ''}</small></span>
            <span class="valeurs">{e.actuelle ?? '?'} → <strong>{e.valeur ?? '?'}</strong></span>
          </label>
        </li>
      {/each}
    </ul>
  </Panneau>
{/if}

<div class="actions">
  <Bouton desactive={enCours} onclick={pointer}>Créer un point de restauration Windows</Bouton>
  <Bouton genre="principal" desactive={enCours || choisies.length === 0} onclick={() => (confirmer = true)}>
    Restaurer ({choisies.length})
  </Bouton>
</div>

{#if confirmer}
  <Dialogue titre="Restaurer ces réglages ?" fermer={() => (confirmer = false)}>
    <p>{choisies.length} réglage(s) reprennent leur valeur d’avant. Les valeurs actuelles sont sauvegardées d’abord.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={restaurer}>Restaurer</Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  li {
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  label {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .nom {
    flex: 1;
    min-width: 0;
  }

  small {
    display: block;
    color: var(--texte-2);
    font-size: 12px;
  }

  .valeurs {
    max-width: 38%;
    text-align: right;
    font: 400 12px var(--police-code);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 16px;
  }
</style>
