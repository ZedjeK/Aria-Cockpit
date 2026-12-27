<!-- Ce qui est parti à la corbeille, ce qui est resté et pourquoi. -->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, octetsLisibles } from 'aria-interface';
  import type { BilanMenage } from '../api';
  import ResteDuMenage from './ResteDuMenage.svelte';

  interface Props {
    bilan: BilanMenage;
    mesure: 'taille' | 'place';
    fermer: () => void;
  }

  let { bilan, mesure, fermer }: Props = $props();
  const nombre = new Intl.NumberFormat('fr-FR');
  const perdus = $derived(bilan.partis.filter((p) => p.perdu));
  const gardes = $derived(bilan.partis.length - perdus.length);
  const titre = $derived(
    gardes === 0
      ? 'Rien n’est parti à la corbeille'
      : `${nombre.format(gardes)} élément${gardes > 1 ? 's' : ''} à la corbeille : ${octetsLisibles(bilan[mesure])}`,
  );
</script>

<!-- Par-dessus la page : la liste où l'on coche est longue, un bilan en haut de page ne se verrait pas. -->
<Dialogue {titre} {fermer}>
  <div class="bilan">
    {#if perdus.length > 0}
      <ASavoir titre="À vérifier">
        Windows ne dit pas avoir gardé dans la corbeille : {perdus.map((p) => p.chemin).join(', ')}. Regarde dans la corbeille s’il y
        est.
      </ASavoir>
    {/if}
    {#if gardes > 0}
      <p>Pour rendre la place au disque, vide la corbeille de Windows. Pour tout retrouver, ouvre-la et restaure.</p>
    {/if}
    {#if bilan.annule}<p class="attention">Arrêté avant la fin : ce qui n’est pas parti reste coché.</p>{/if}
    {#if bilan.nombreRestes > 0}
      <ResteDuMenage titre="Restés à leur place" restes={bilan.restes} total={bilan.nombreRestes} />
    {/if}
  </div>
  {#snippet pied()}
    <Bouton genre="principal" onclick={fermer}>Fermer</Bouton>
  {/snippet}
</Dialogue>

<style>
  .bilan {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  p {
    margin: 0;
    font-size: 13px;
  }

  .attention {
    color: var(--orange);
  }
</style>
