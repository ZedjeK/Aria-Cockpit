<!-- Ce qui va partir à la corbeille, ce qui restera et pourquoi. Rien ne bouge avant « Mettre à la corbeille ». -->
<script lang="ts">
  import { Bouton, Dialogue, octetsLisibles } from 'aria-interface';
  import type { ApercuMenage } from '../api';
  import ResteDuMenage from './ResteDuMenage.svelte';

  interface Props {
    apercu: ApercuMenage;
    mesure: 'taille' | 'place';
    fermer: () => void;
    surAccord: () => void;
  }

  let { apercu, mesure, fermer, surAccord }: Props = $props();
  const nombre = new Intl.NumberFormat('fr-FR');
  const pluriel = (n: number, nom: string): string => `${nombre.format(n)} ${nom}${n > 1 ? 's' : ''}`;
  const autres = $derived(apercu.nombre - apercu.elements.length);
</script>

<Dialogue titre={apercu.nombre > 0 ? 'Mettre à la corbeille ?' : 'Rien ne peut partir'} {fermer}>
  {#if apercu.nombre > 0}
    <p>
      <strong>{pluriel(apercu.nombre, 'élément')}, {octetsLisibles(apercu[mesure])}</strong>
      {#if apercu.dossiers > 0}
        · {pluriel(apercu.dossiers, 'dossier')} avec tout {apercu.dossiers > 1 ? 'leur' : 'son'} contenu, {pluriel(apercu.fichiers, 'fichier')}
        en tout
      {/if}
      {#if apercu.compris > 0}· {nombre.format(apercu.compris)} déjà dans un dossier coché{/if}
    </p>
    <ul>
      {#each apercu.elements as e (e)}
        <li>
          <span class="chemin">{#if e.genre === 'dossier'}<small>Dossier</small>{/if}{e.chemin}</span>
          <span class="poids">{octetsLisibles(e[mesure])}</span>
        </li>
      {/each}
      {#if autres > 0}<li class="discret">et {pluriel(autres, 'autre')}, plus léger{autres > 1 ? 's' : ''}</li>{/if}
    </ul>
    {#if apercu.doublons > 0}
      <p>
        {pluriel(apercu.doublons, 'doublon')} : une copie de chaque fichier reste. Elle est relue en entier juste avant, et rien ne
        part si elle a changé.
      </p>
    {/if}
    {#if apercu.incomplet}
      <p class="attention">
        Un dossier part en entier : il contient peut-être aussi des fichiers que l’analyse n’a pas comptés (filtres, arrêt avant la
        fin ou accès refusé).
      </p>
    {/if}
  {/if}
  {#if apercu.nombreEcartes > 0}
    <ResteDuMenage titre="Resteront à leur place" restes={apercu.ecartes} total={apercu.nombreEcartes} />
  {/if}
  {#if apercu.nombre > 0}
    <p class="discret">
      Tu peux tout remettre en place depuis la corbeille de Windows. La place n’est rendue qu’une fois la corbeille vidée. Ce
      qu’elle ne peut pas garder ne part pas : l’appli te dira quoi, et pourquoi.
    </p>
  {/if}
  {#snippet pied()}
    <Bouton genre="discret" onclick={fermer}>{apercu.nombre > 0 ? 'Annuler' : 'Fermer'}</Bouton>
    {#if apercu.nombre > 0}<Bouton genre="principal" onclick={surAccord}>Mettre à la corbeille</Bouton>{/if}
  {/snippet}
</Dialogue>

<style>
  p {
    margin: 0;
    font-size: 13px;
  }

  ul {
    max-height: 260px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    font-size: 13px;
  }

  li {
    display: flex;
    gap: 12px;
    padding: 6px 8px 6px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .chemin {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .poids {
    font: 400 12px var(--police-code);
    white-space: nowrap;
  }

  small {
    margin-right: 8px;
    padding: 1px 5px;
    border: 1px solid var(--ligne);
    color: var(--texte-2);
    font-size: 11px;
  }

  .attention {
    color: var(--orange);
  }
</style>
