<!-- Ce qui est coché pour la corbeille, collé en bas de la page dans toutes les vues. Rien ne part d'ici : le bouton ouvre l'aperçu. -->
<script lang="ts">
  import { Bouton, octetsLisibles } from 'aria-interface';

  interface Props {
    /** Ce qui partirait, sans rien compter deux fois. */
    total: { nombre: number; poids: number };
    /** Combien de cases sont cochées. */
    coches: number;
    desactive: boolean;
    enPreparation: boolean;
    surDecocher: () => void;
    surPreparer: () => void;
  }

  let { total, coches, desactive, enPreparation, surDecocher, surPreparer }: Props = $props();
  const nombre = new Intl.NumberFormat('fr-FR');
  const compris = $derived(coches - total.nombre);
</script>

<div class="barre" role="region" aria-label="Éléments cochés">
  <p role="status">
    <strong>{nombre.format(total.nombre)} élément{total.nombre > 1 ? 's' : ''} coché{total.nombre > 1 ? 's' : ''}</strong>
    · {octetsLisibles(total.poids)}
    {#if compris > 0}
      <small>{nombre.format(compris)} autre{compris > 1 ? 's' : ''} déjà dans un dossier coché</small>
    {/if}
  </p>
  <Bouton genre="discret" {desactive} onclick={surDecocher}>Tout décocher</Bouton>
  <Bouton genre="principal" {desactive} onclick={surPreparer}>
    {enPreparation ? 'Vérification…' : 'Mettre à la corbeille…'}
  </Bouton>
</div>

<style>
  .barre {
    position: sticky;
    z-index: 3;
    bottom: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    margin-top: 16px;
    padding: 12px 16px;
    border: 1px solid var(--cyan);
    background: var(--panneau);
  }

  p {
    flex: 1 1 220px;
    margin: 0;
  }

  small {
    display: block;
    color: var(--texte-2);
    font-size: 12px;
  }
</style>
