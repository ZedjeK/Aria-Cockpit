<!-- Des éléments restés à leur place, chacun avec sa raison. -->
<script lang="ts">
  import type { ResteMenage } from '../api';

  interface Props {
    titre: string;
    restes: readonly ResteMenage[];
    /** Combien en tout : la liste en nomme cent au plus. */
    total: number;
  }

  let { titre, restes, total }: Props = $props();
  const nombre = new Intl.NumberFormat('fr-FR');
</script>

<div>
  <strong>{titre} ({nombre.format(total)})</strong>
  <ul>
    {#each restes as r (r)}
      <li>{r.chemin}<small>{r.raison}</small></li>
    {/each}
    {#if total > restes.length}<li class="discret">et {nombre.format(total - restes.length)} de plus</li>{/if}
  </ul>
</div>

<style>
  div {
    font-size: 13px;
  }

  ul {
    max-height: 180px;
    margin: 6px 0 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    padding: 6px 8px 6px 0;
    border-bottom: 1px solid var(--ligne);
    overflow-wrap: anywhere;
  }

  small {
    display: block;
    color: var(--orange);
    font-size: 12px;
  }
</style>
