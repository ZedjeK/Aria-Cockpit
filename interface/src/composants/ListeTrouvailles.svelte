<!--
  Des éléments sortis de l'arborescence, triables : les plus gros fichiers, ou les résultats d'une recherche. Un clic sur
  un nom le choisit : le tableau et la carte le suivent. Une case le coche pour la corbeille.
-->
<script lang="ts">
  import { octetsLisibles } from 'aria-interface';
  import type { TrouvailleEspace } from '../api';
  import {
    choixDeLaTrouvaille,
    cocheDeLaTrouvaille,
    memeChoix,
    trierLesTrouvailles,
    type Choix,
    type Coche,
    type ColonneTrouvaille,
  } from '../espace';

  interface Props {
    trouvailles: readonly TrouvailleEspace[];
    choix: Choix | null;
    surChoix: (choix: Choix) => void;
    surMontrer: (trouvaille: TrouvailleEspace) => void;
    /** Ce qui est coché pour la corbeille, par sa clé. */
    coches: ReadonlyMap<string, Coche>;
    desactive: boolean;
    surCocher: (elements: readonly Coche[], oui: boolean) => void;
  }

  let { trouvailles, choix, surChoix, surMontrer, coches, desactive, surCocher }: Props = $props();

  /** Combien de lignes s'ajoutent à la fois : des milliers d'un coup ralentiraient la page. */
  const PAS = 200;
  const COLONNES: { id: ColonneTrouvaille; titre: string; nombre: boolean }[] = [
    { id: 'nom', titre: 'Nom', nombre: false },
    { id: 'taille', titre: 'Taille', nombre: true },
    { id: 'place', titre: 'Sur le disque', nombre: true },
    { id: 'modifie', titre: 'Modifié', nombre: true },
    { id: 'chemin', titre: 'Dossier', nombre: false },
  ];

  let tri = $state.raw<{ colonne: ColonneTrouvaille; inverse: boolean }>({ colonne: 'taille', inverse: false });
  let montrees = $state(PAS);

  const tries = $derived(trierLesTrouvailles(trouvailles, tri));
  const visibles = $derived(tries.slice(0, montrees));
  const cochables = $derived(visibles.map(cocheDeLaTrouvaille).filter((c) => c !== null));
  const cochees = $derived(cochables.filter((c) => coches.has(c.cle)).length);
  const nombre = new Intl.NumberFormat('fr-FR');

  function sens(c: (typeof COLONNES)[number]): 'ascending' | 'descending' | 'none' {
    if (tri.colonne !== c.id) return 'none';
    return c.nombre === tri.inverse ? 'ascending' : 'descending';
  }

  const dateDe = (secondes: number): string => (secondes > 0 ? new Date(secondes * 1000).toLocaleDateString('fr-FR') : '');
</script>

<table>
  <thead>
    <tr>
      <th scope="col" class="cocher">
        <input
          type="checkbox"
          aria-label="Cocher toutes les lignes montrées"
          title="Cocher toutes les lignes montrées"
          checked={cochables.length > 0 && cochees === cochables.length}
          indeterminate={cochees > 0 && cochees < cochables.length}
          disabled={desactive || cochables.length === 0}
          onchange={(e) => {
            surCocher(cochables, e.currentTarget.checked);
            // Une dernière copie se refuse : la case redit ce qui est vraiment coché.
            e.currentTarget.checked = cochees === cochables.length;
          }}
        />
      </th>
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
      {@const choisi = memeChoix(choix, choixDeLaTrouvaille(f))}
      {@const coche = cocheDeLaTrouvaille(f)}
      <tr class:choisi aria-current={choisi ? 'true' : undefined}>
        <td class="cocher">
          {#if coche}
            <input
              type="checkbox"
              aria-label={`Cocher ${f.nom}`}
              checked={coches.has(coche.cle)}
              disabled={desactive}
              onchange={(e) => {
                surCocher([coche], e.currentTarget.checked);
                e.currentTarget.checked = coches.has(coche.cle);
              }}
            />
          {/if}
        </td>
        <td class="nom"><button type="button" title={f.nom} onclick={() => surChoix(choixDeLaTrouvaille(f))}>{#if f.genre === 'dossier'}<small>Dossier</small>{/if}{f.nom}</button></td>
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

  th.cocher {
    width: 28px;
  }

  .cocher {
    text-overflow: clip;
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

  /* Au clavier, la barre du bas ne cache pas la ligne atteinte. */
  td :is(input, button) {
    scroll-margin-bottom: 110px;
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

  small {
    margin-right: 8px;
    padding: 1px 5px;
    border: 1px solid var(--ligne);
    color: var(--texte-2);
    font-size: 11px;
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
