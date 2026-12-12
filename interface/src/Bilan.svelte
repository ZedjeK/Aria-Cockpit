<!--
  Ce qu'une application ou une restauration de réglages a donné.
-->
<script lang="ts">
  import { Panneau } from 'aria-interface';
  import type { Bilan } from './api';

  interface Props {
    bilan: Bilan;
  }

  let { bilan }: Props = $props();

  const echecs = $derived(bilan.resultats.filter((r) => r.statut === 'echec').length);
  const redemarrer = $derived(bilan.resultats.some((r) => r.redemarrage && r.statut === 'modifie'));
</script>

<Panneau titre="Résultat">
  {#if bilan.erreur}
    <p class="echec">{bilan.erreur}</p>
  {:else}
    <p>
      {bilan.resultats.length - echecs} réglage(s) modifié(s){echecs > 0 ? `, ${echecs} échec(s)` : ''}.
      {redemarrer ? 'Redémarre le PC pour finir.' : ''}
    </p>
    <ul>
      {#each bilan.resultats as r, i (i)}
        <li>
          <span class:echec={r.statut === 'echec'}>{r.statut === 'echec' ? 'Échec' : 'Fait'}</span>
          <span class="nom">{r.nom}<small>{r.erreur ?? `${r.avant} → ${r.apres}`}</small></span>
        </li>
      {/each}
    </ul>
    <p class="discret">{bilan.pointMessage}</p>
  {/if}
</Panneau>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  li {
    display: flex;
    gap: 12px;
    padding: 6px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .nom {
    flex: 1;
  }

  small {
    display: block;
    color: var(--texte-2);
  }

  .echec {
    color: var(--orange);
  }
</style>
