<!--
  Les fichiers identiques d'une analyse, groupe par groupe. Cocher une copie la prépare pour la corbeille ; la dernière de
  chaque groupe, et celles que Windows protège, ne se cochent pas. Rust le revérifie avant d'agir (doublons.rs).
-->
<script lang="ts">
  import { ASavoir, Bouton, Panneau, octetsLisibles } from 'aria-interface';
  import type { CopieEspace, EtapeEspace, GroupeEspace } from '../api';
  import { UNITES, choixDeLaTrouvaille, cocheDeLaTrouvaille, copiesGardees, memeChoix } from '../espace';
  import { espace } from '../espace.svelte';

  interface Props {
    /** Celui qu'une autre vue a choisi : on peut chercher dedans. */
    dossierChoisi: EtapeEspace | undefined;
    mesure: 'taille' | 'place';
    desactive: boolean;
    surMontrer: (copie: CopieEspace) => void;
  }

  let { dossierChoisi, mesure, desactive, surMontrer }: Props = $props();
  const uid = $props.id();

  /** Combien de groupes, et de copies par groupe, se montrent à la fois. */
  const PAS = 50;
  const COPIES = 20;
  let montres = $state(PAS);
  /** Les groupes dont toutes les copies se montrent. */
  let depliees = $state.raw<ReadonlySet<string>>(new Set());

  const d = $derived(espace.doublons);
  const proposee = $derived(espace.doublonsDans ?? dossierChoisi);
  const nombre = new Intl.NumberFormat('fr-FR');
  const pluriel = (n: number, nom: string): string => `${nombre.format(n)} ${nom}${n > 1 ? 's' : ''}`;
  const dateDe = (secondes: number): string =>
    secondes > 0 ? new Date(secondes * 1000).toLocaleDateString('fr-FR') : 'date inconnue';
  const copiesMontrees = (g: GroupeEspace): CopieEspace[] =>
    depliees.has(g.empreinte) ? g.copies : g.copies.slice(0, COPIES);

  function chercher(e: SubmitEvent) {
    e.preventDefault();
    if (desactive) return;
    montres = PAS;
    depliees = new Set();
    void espace.chercherDesDoublons();
  }
</script>

<Panneau titre="Doublons" titreCache>
  <p id="{uid}-aide" class="discret">
    Les fichiers de même taille sont comparés, puis lus en entier (SHA-256) : un doublon annoncé est identique octet pour octet.
    Rien n’est modifié. Sur un gros disque, la lecture peut durer.
  </p>
  <form onsubmit={chercher} aria-describedby="{uid}-aide">
    <label for="{uid}-min">Taille minimum</label>
    <div class="rang">
      <input id="{uid}-min" type="number" min="0" step="any" bind:value={espace.doublonsMin.nombre} />
      <select aria-label="Unité de la taille minimum" bind:value={espace.doublonsMin.unite}>
        {#each UNITES as u (u.nom)}<option value={u.octets}>{u.nom}</option>{/each}
      </select>
    </div>
    <span>Où</span>
    <div class="rang" role="group" aria-label="Où chercher les doublons">
      <button type="button" class="choix" aria-pressed={!espace.doublonsDans} onclick={() => (espace.doublonsDans = null)}>
        Toute l’analyse
      </button>
      <button
        type="button"
        class="choix"
        aria-pressed={espace.doublonsDans !== null}
        disabled={!proposee}
        onclick={() => (espace.doublonsDans = proposee ?? null)}
      >
        {proposee ? `Dans ${proposee.nom}` : 'Dans le dossier choisi : aucun'}
      </button>
    </div>
    <div class="actions"><Bouton type="submit" {desactive}>Chercher les doublons</Bouton></div>
  </form>
</Panneau>

{#if espace.erreurDesDoublons}
  <ASavoir titre="Recherche impossible">{espace.erreurDesDoublons}</ASavoir>
{:else if d}
  <Panneau titre="Fichiers identiques" titreCache>
    <p class="discret" role="status">
      {#if d.arretee}
        Recherche arrêtée avant la fin : rien n’est annoncé, car rien n’était encore vérifié en entier.
      {:else if d.nombre === 0}
        Aucun doublon{d.dans ? ` dans ${d.dans.nom}` : ''}.
      {:else}
        <strong>{pluriel(d.nombre, 'groupe')}</strong>{d.dans ? ` dans ${d.dans.nom}` : ''} ·
        <strong>{nombre.format(d.enTrop)} copie{d.enTrop > 1 ? 's' : ''} en trop</strong> ·
        <strong>{octetsLisibles(d[mesure])}</strong> à récupérer{d.groupes.length < d.nombre
          ? ` ; les ${nombre.format(d.groupes.length)} groupes qui pèsent le plus sont montrés`
          : ''}
      {/if}
    </p>
    {#if d.illisibles > 0}
      <p class="discret">
        {d.illisibles > 1 ? `${nombre.format(d.illisibles)} dossiers ou fichiers n’ont` : 'Un dossier ou un fichier n’a'} pas pu être
        lu{d.illisibles > 1 ? 's' : ''} : accès refusé, ouvert ailleurs, ou changé entre-temps.
      </p>
    {/if}
    {#if d.enLigne > 0}
      <p class="discret">
        {d.enLigne > 1
          ? `${nombre.format(d.enLigne)} fichiers restés en ligne : laissés de côté, les lire les téléchargerait.`
          : 'Un fichier resté en ligne : laissé de côté, le lire le téléchargerait.'}
      </p>
    {/if}
    {#if d.groupes.length > 0}
      <div class="rang presel" role="group" aria-label="Cocher les copies en trop">
        <span>Cocher les copies en trop, en gardant :</span>
        <Bouton petit {desactive} onclick={() => espace.garderDansChaqueGroupe('ancienne')}>La plus ancienne</Bouton>
        <Bouton petit {desactive} onclick={() => espace.garderDansChaqueGroupe('recente')}>La plus récente</Bouton>
      </div>
      <ol>
        {#each d.groupes.slice(0, montres) as g (g.empreinte)}
          {@const gardees = copiesGardees(g, espace.coches)}
          <li>
            <p class="tete" title="SHA-256 : {g.empreinte}">
              <strong>{nombre.format(g.nombre)} copies</strong> · {octetsLisibles(g.poids)} chacune · {octetsLisibles(g[mesure])} à récupérer
            </p>
            <ul>
              {#each copiesMontrees(g) as c, i (c)}
                {@const coche = c.protegee === null ? cocheDeLaTrouvaille(c) : null}
                {@const cochee = coche !== null && espace.coches.has(coche.cle)}
                {@const derniere = !cochee && gardees <= 1}
                {@const choisie = memeChoix(espace.choix, choixDeLaTrouvaille(c))}
                <li class="copie" class:cochee class:choisie aria-current={choisie ? 'true' : undefined}>
                  <input
                    type="checkbox"
                    aria-label={`Cocher ${c.nom}, dans ${c.chemin}`}
                    title={derniere && coche ? 'Une copie au moins reste toujours' : undefined}
                    checked={cochee}
                    disabled={desactive || coche === null || derniere}
                    onchange={(e) => {
                      if (coche) espace.cocher([coche], e.currentTarget.checked);
                      e.currentTarget.checked = coche !== null && espace.coches.has(coche.cle);
                    }}
                  />
                  <span class="fichier">
                    <button type="button" class="nom" title={c.nom} onclick={() => void espace.choisir(choixDeLaTrouvaille(c))}>
                      {c.nom}
                    </button>
                    <span class="chemin" title={c.chemin}>{c.chemin}</span>
                    {#if c.protegee !== null}<span class="raison">Reste à sa place ({c.protegee})</span>{/if}
                  </span>
                  <span class="date">
                    {dateDe(c.modifie)}
                    {#if i === 0 && c.modifie < (g.copies.at(-1)?.modifie ?? 0)}<small>la plus ancienne</small>{/if}
                    {#if derniere && coche}<small class="gardee">gardée</small>{/if}
                  </span>
                  <Bouton petit {desactive} onclick={() => espace.garderDansChaqueGroupe({ dossier: c.dossier })}>
                    Garder ce dossier<span class="cache"> : {c.chemin}, dans tous les groupes</span>
                  </Bouton>
                  <button
                    type="button"
                    class="montrer"
                    aria-label={`Montrer ${c.nom} dans l’Explorateur`}
                    title="Montrer dans l’Explorateur"
                    onclick={() => surMontrer(c)}
                  >
                    ↗
                  </button>
                </li>
              {/each}
            </ul>
            {#if g.copies.length > copiesMontrees(g).length}
              <button type="button" class="suite" onclick={() => (depliees = new Set([...depliees, g.empreinte]))}>
                Montrer toutes les copies ({nombre.format(g.copies.length)})
              </button>
            {/if}
          </li>
        {/each}
      </ol>
      {#if d.groupes.length > montres}
        <button type="button" class="suite" onclick={() => (montres += PAS)}>
          Montrer la suite ({nombre.format(d.groupes.length - montres)})
        </button>
      {/if}
    {/if}
  </Panneau>
{/if}

<style>
  form {
    display: grid;
    grid-template-columns: minmax(150px, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 10px 16px;
    font-size: 13px;
  }

  .rang {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }

  input[type='number'] {
    width: 90px;
  }

  .actions {
    grid-column: 2;
    margin-top: 4px;
  }

  .choix {
    padding: 4px 10px;
    border: 1px solid var(--ligne);
    background: none;
    color: var(--texte-2);
    font: 500 12px var(--police);
    cursor: pointer;
  }

  .choix[aria-pressed='true'] {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  .choix:disabled {
    cursor: default;
    opacity: 0.6;
  }

  .presel {
    margin: 10px 0;
    font-size: 13px;
  }

  ol,
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ol > li {
    margin-top: 12px;
    border: 1px solid var(--ligne);
  }

  .tete {
    margin: 0;
    padding: 8px 12px;
    border-bottom: 1px solid var(--ligne);
    font-size: 13px;
  }

  .copie {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) max-content max-content max-content;
    align-items: center;
    gap: 4px 12px;
    padding: 6px 12px;
    font-size: 13px;
  }

  .copie + .copie {
    border-top: 1px solid var(--ligne);
  }

  .choisie {
    background: color-mix(in srgb, var(--cyan) 14%, transparent);
    box-shadow: inset 3px 0 0 var(--cyan);
  }

  .cochee .nom {
    color: var(--texte-2);
    text-decoration: line-through;
  }

  .fichier {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .nom,
  .chemin {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nom {
    padding: 2px 0;
    border: 0;
    background: none;
    color: var(--texte);
    font: 500 13px var(--police);
    text-align: left;
    cursor: pointer;
  }

  .chemin,
  .raison,
  .date {
    color: var(--texte-2);
    font-size: 12px;
  }

  .raison {
    color: var(--orange);
  }

  .date {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
  }

  .gardee {
    color: var(--cyan);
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
    margin: 10px 12px;
    padding: 6px 12px;
    border: 1px solid var(--ligne);
    background: none;
    color: var(--cyan);
    font: 500 13px var(--police);
    cursor: pointer;
  }

  button:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: 2px;
  }

  /* Au clavier, la barre du bas ne cache pas la ligne atteinte. */
  .copie :is(input, button) {
    scroll-margin-bottom: 110px;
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
    form {
      grid-template-columns: minmax(0, 1fr);
      gap: 6px;
    }

    .actions {
      grid-column: 1;
    }

    .copie {
      grid-template-columns: 20px minmax(0, 1fr) max-content;
    }

    .date {
      grid-row: 2;
      grid-column: 2;
      flex-direction: row;
      gap: 8px;
    }
  }
</style>
