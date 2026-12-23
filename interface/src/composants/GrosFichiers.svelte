<!--
  Les plus gros fichiers de l'analyse, triables. Un clic sur un nom le choisit : le tableau et la carte le suivent.
-->
<script lang="ts">
  import { octetsLisibles } from 'aria-interface';
  import type { GrosFichier } from '../api';
  import { memeChoix, trierLesGros, type Choix, type ColonneGros } from '../espace';

  interface Props {
    fichiers: readonly GrosFichier[];
    choix: Choix | null;
    surChoix: (choix: Choix) => void;
    surMontrer: (fichier: GrosFichier) => void;
  }

  let { fichiers, choix, surChoix, surMontrer }: Props = $props();

  /** Combien de lignes s'ajoutent à la fois : mille d'un coup ralentiraient la page. */
  const PAS = 200;
  const COLONNES: { id: ColonneGros; titre: string; nombre: boolean }[] = [
    { id: 'nom', titre: 'Nom', nombre: false },
    { id: 'taille', titre: 'Taille', nombre: true },
    { id: 'place', titre: 'Sur le disque', nombre: true },
    { id: 'modifie', titre: 'Modifié', nombre: true },
    { id: 'chemin', titre: 'Dossier', nombre: false },
  ];

  let tri = $state.raw<{ colonne: ColonneGros; inverse: boolean }>({ colonne: 'taille', inverse: false });
  let montrees = $state(PAS);

  const tries = $derived(trierLesGros(fichiers, tri));
  const visibles = $derived(tries.slice(0, montrees));
  const total = $derived(fichiers.reduce((s, f) => s + f.taille, 0));
  const nombre = new Intl.NumberFormat('fr-FR');

  const choixDuFichier = (f: GrosFichier): Choix => ({ genre: 'fichier', id: f.dossier, nom: f.nom });

  function sens(c: (typeof COLONNES)[number]): 'ascending' | 'descending' | 'none' {
    if (tri.colonne !== c.id) return 'none';
    return c.nombre === tri.inverse ? 'ascending' : 'descending';
  }

  const dateDe = (secondes: number): string => (secondes > 0 ? new Date(secondes * 1000).toLocaleDateString('fr-FR') : '');
</script>

{#if fichiers.length === 0}
  <p class="discret">Aucun fichier dans cette analyse.</p>
{:else}
  <p class="discret">
    {fichiers.length > 1 ? `Les ${nombre.format(fichiers.length)} plus gros fichiers pèsent` : 'Le plus gros fichier pèse'}
    {octetsLisibles(total)}.
  </p>
  <table>
    <thead>
      <tr>
        {#each COLONNES as c (c.id)}
          <th scope="col" aria-sort={sens(c)} class:nombre={c.nombre} class:dossier={c.id === 'chemin'}>
            <button type="button" onclick={() => (tri = { colonne: c.id, inverse: tri.colonne === c.id && !tri.inverse })}>
              {c.titre}<span aria-hidden="true">{sens(c) === 'none' ? '' : sens(c) === 'ascending' ? ' ▲' : ' ▼'}</span>
            </button>
          </th>
        {/each}
        <th scope="col"><span class="cache">Explorateur</span></th>
      </tr>
    </thead>
    <tbody>
      {#each visibles as f (f)}
        {@const choisi = memeChoix(choix, choixDuFichier(f))}
        <tr class:choisi aria-current={choisi ? 'true' : undefined}>
          <td class="nom"><button type="button" title={f.nom} onclick={() => surChoix(choixDuFichier(f))}>{f.nom}</button></td>
          <td class="nombre forte">{octetsLisibles(f.taille)}</td>
          <td class="nombre">{octetsLisibles(f.place)}</td>
          <td class="nombre">{dateDe(f.modifie)}</td>
          <td class="dossier" title={f.chemin}>{f.chemin}</td>
          <td>
            <button
              type="button"
              class="montrer"
              aria-label={`Montrer ${f.nom} dans l’Explorateur`}
              title="Montrer dans l’Explorateur"
              onclick={() => surMontrer(f)}
            >
              ↗
            </button>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if tries.length > montrees}
    <button type="button" class="suite" onclick={() => (montrees += PAS)}>
      Montrer la suite ({nombre.format(tries.length - montrees)})
    </button>
  {/if}
{/if}

<style>
  table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    font-size: 13px;
  }

  th {
    padding: 0 10px 6px 0;
    border-bottom: 1px solid var(--ligne);
    text-align: left;
  }

  th.nombre {
    width: 112px;
  }

  th:last-child {
    width: 36px;
  }

  th button {
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--texte-2);
    font: 700 12px var(--police);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
    cursor: pointer;
  }

  th[aria-sort='ascending'] button,
  th[aria-sort='descending'] button {
    color: var(--cyan);
  }

  td {
    height: 30px;
    padding: 0 10px 0 0;
    overflow: hidden;
    border-bottom: 1px solid var(--ligne);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  td:last-child {
    padding: 0;
    text-overflow: clip;
  }

  .nombre {
    text-align: right;
  }

  td.nombre {
    color: var(--texte-2);
    font: 400 12px var(--police-code);
  }

  td.forte {
    color: var(--texte);
  }

  td.dossier {
    color: var(--texte-2);
    font-size: 12px;
  }

  .nom button {
    width: 100%;
    padding: 6px 4px;
    overflow: hidden;
    border: 0;
    background: none;
    color: var(--texte);
    font: 500 13px var(--police);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  tr.choisi {
    background: color-mix(in srgb, var(--cyan) 14%, transparent);
    box-shadow: inset 3px 0 0 var(--cyan);
  }

  .montrer {
    padding: 4px 8px;
    border: 0;
    background: none;
    color: var(--cyan);
    font-size: 14px;
    cursor: pointer;
  }

  .suite {
    margin-top: 10px;
    padding: 6px 12px;
    border: 1px solid var(--ligne);
    background: none;
    color: var(--cyan);
    font: 500 13px var(--police);
    cursor: pointer;
  }

  button:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: -2px;
  }

  .cache {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (max-width: 900px) {
    .dossier {
      display: none;
    }
  }
</style>
