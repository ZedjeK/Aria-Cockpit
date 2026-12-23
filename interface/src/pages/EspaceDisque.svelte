<!--
  L'espace disque : les disques du PC, et ce qui prend la place, dossier par dossier. Lecture seule. L'analyse vit dans
  espace.svelte.ts : elle continue quand on change de page. La page ne donne à Rust que des numéros de dossiers.
-->
<script lang="ts">
  import {
    ASavoir,
    Bouton,
    Jauge,
    Panneau,
    TacheEnCours,
    messageErreur,
    octetsLisibles,
    taches,
    type Outils,
  } from 'aria-interface';
  import { montrerDansLExplorateur, type LigneEspace, type TriEspace } from '../api';
  import { analyseEnCours, mesureDe } from '../espace';
  import { ANALYSE_A_L_OUVERTURE, analyseALOuverture, espace } from '../espace.svelte';

  interface Props {
    reglages: Outils['reglages'];
    signaler: Outils['signaler'];
  }

  let { reglages, signaler }: Props = $props();
  let ouverte = false;

  // Les réglages arrivent un instant après la page : ils disent si l'analyse part toute seule.
  $effect(() => {
    if (!reglages || ouverte) return;
    ouverte = true;
    void espace.ouvrir(analyseALOuverture(reglages.appli[ANALYSE_A_L_OUVERTURE]));
  });

  const nombre = new Intl.NumberFormat('fr-FR');
  const COLONNES: { id: TriEspace['colonne']; titre: string }[] = [
    { id: 'nom', titre: 'Nom' },
    { id: 'taille', titre: 'Taille' },
    { id: 'place', titre: 'Sur le disque' },
    { id: 'fichiers', titre: 'Fichiers' },
    { id: 'modifie', titre: 'Modifié' },
  ];

  const mesure = $derived(mesureDe(espace.tri));
  const racine = $derived(espace.bilan?.racine ?? null);
  const tache = $derived(analyseEnCours(taches));
  const duree = $derived(Math.max(1, Math.round((espace.bilan?.dureeMs ?? 0) / 1000)));

  function sens(colonne: TriEspace['colonne']): 'ascending' | 'descending' | 'none' {
    if (espace.tri.colonne !== colonne) return 'none';
    return (colonne === 'nom') === espace.tri.inverse ? 'descending' : 'ascending';
  }

  function nomDe(ligne: LigneEspace): string {
    if (ligne.genre === 'fichiers') return ligne.fichiers > 1 ? `${nombre.format(ligne.fichiers)} fichiers ici` : '1 fichier ici';
    if (ligne.genre === 'reste') return `${nombre.format(ligne.nombre)} autres, plus loin dans ce tri`;
    return ligne.nom;
  }

  const dateDe = (secondes: number): string => (secondes > 0 ? new Date(secondes * 1000).toLocaleDateString('fr-FR') : '');

  /** « Ce PC » réunit des disques : ce n'est pas un dossier que l'Explorateur sait montrer. */
  const seMontre = (ligne: LigneEspace): boolean =>
    ligne.genre === 'fichier' || (ligne.genre === 'dossier' && !(ligne.id === 0 && ligne.nom === 'Ce PC'));

  async function montrer(ligne: LigneEspace) {
    if (!espace.bilan) return;
    try {
      await montrerDansLExplorateur(espace.bilan.numero, ligne.id, ligne.genre === 'fichier' ? ligne.nom : null);
    } catch (e) {
      signaler(messageErreur(e), true);
    }
  }
</script>

<h1>Espace disque</h1>
<p class="sous-titre">Ce qui prend la place sur ton PC, dossier par dossier. Rien n’est modifié ni supprimé.</p>

{#if espace.erreur}
  <ASavoir titre="Lecture impossible">{espace.erreur}</ASavoir>
{/if}

<Panneau titre="Disques" accentue>
  {#if espace.disques === null}
    <p class="discret">Lecture des disques…</p>
  {:else if espace.disques.length === 0}
    <p class="discret">Aucun disque trouvé.</p>
  {:else}
    <ul>
      {#each espace.disques as d (d.chemin)}
        <li>
          <span class="jauge">
            <Jauge
              etiquette={d.chemin}
              fraction={d.total > 0 ? (d.total - d.libre) / d.total : null}
              mesure={`${octetsLisibles(d.libre)} libres sur ${octetsLisibles(d.total)}`}
            />
            {#if d.nom || d.genre === 'amovible'}
              <small>{[d.nom, d.genre === 'amovible' ? 'amovible' : ''].filter(Boolean).join(' · ')}</small>
            {/if}
          </span>
          <Bouton petit desactive={espace.enCours} onclick={() => void espace.analyser({ genre: 'disque', chemin: d.chemin })}>
            Analyser {d.chemin}
          </Bouton>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="actions">
    <Bouton desactive={espace.enCours} onclick={() => void espace.analyserUnDossier()}>Analyser un dossier…</Bouton>
    <Bouton
      genre="principal"
      desactive={espace.enCours || !espace.disques?.length}
      onclick={() => void espace.analyser({ genre: 'pc' })}
    >
      {espace.enCours ? 'Analyse en cours…' : 'Analyser tout le PC'}
    </Bouton>
  </div>
  {#if tache}
    {#key tache.id}
      <TacheEnCours {tache} {signaler} />
    {/key}
  {/if}
</Panneau>

{#if espace.enCours && !espace.bilan}
  <p class="discret">« Annuler » arrête l’analyse et garde ce qui a déjà été lu.</p>
{:else if racine && espace.bilan}
  <Panneau titre={racine.nom}>
    <p class="discret" role="status">
      {octetsLisibles(racine.taille)} dans {nombre.format(racine.fichiers)} fichiers et {nombre.format(racine.dossiers)}
      dossiers, {octetsLisibles(racine.place)} occupés sur le disque · lu en {duree} s
    </p>
    {#if espace.bilan.arretee}
      <p class="attention">Analyse arrêtée avant la fin : les tailles ne comptent que ce qui a été lu.</p>
    {/if}
    {#if racine.illisibles > 0}
      <p class="discret">
        {racine.illisibles > 1 ? `${nombre.format(racine.illisibles)} dossiers n’ont` : 'Un dossier n’a'} pas pu être lu{racine.illisibles >
        1
          ? 's'
          : ''} : Windows en réserve l’accès. {racine.illisibles > 1 ? 'Leur' : 'Son'} contenu n’est pas compté.
      </p>
    {/if}

    <div class="defile">
      <table>
        <thead>
          <tr>
            {#each COLONNES as c (c.id)}
              <th scope="col" aria-sort={sens(c.id)} class:nombre={c.id !== 'nom'}>
                <button type="button" onclick={() => void espace.trier(c.id)}>
                  {c.titre}<span aria-hidden="true">{sens(c.id) === 'none' ? '' : sens(c.id) === 'ascending' ? ' ▲' : ' ▼'}</span>
                </button>
              </th>
            {/each}
            <th scope="col"><span class="cache">Explorateur</span></th>
          </tr>
        </thead>
        <tbody>
          {#each espace.rangees as r (r.cle)}
            <tr>
              <td class="nom" style:--niveau={r.niveau}>
                <span class="part" aria-hidden="true"><i style:width={`${r.part * 100}%`}></i></span>
                {#if r.ligne.ouvrable}
                  <button
                    type="button"
                    class="ouvrir"
                    aria-expanded={r.ouverte}
                    title={r.ligne.nom}
                    onclick={() => void espace.basculer(r.ligne)}
                  >
                    <span class="fleche" class:ouverte={r.ouverte} aria-hidden="true">▸</span>
                    <span class="texte" class:reuni={r.ligne.genre !== 'dossier'}>{nomDe(r.ligne)}</span>
                  </button>
                {:else}
                  <span class="feuille" title={r.ligne.nom}>
                    <span class="texte" class:reuni={r.ligne.genre === 'reste'}>{nomDe(r.ligne)}</span>
                  </span>
                {/if}
              </td>
              <td class="nombre" class:forte={mesure === 'taille'}>{octetsLisibles(r.ligne.taille)}</td>
              <td class="nombre" class:forte={mesure === 'place'}>{octetsLisibles(r.ligne.place)}</td>
              <td class="nombre">{r.ligne.genre === 'fichier' ? '' : nombre.format(r.ligne.fichiers)}</td>
              <td class="nombre">{dateDe(r.ligne.modifie)}</td>
              <td>
                {#if seMontre(r.ligne)}
                  <button
                    type="button"
                    class="montrer"
                    aria-label={`Montrer ${r.ligne.nom} dans l’Explorateur`}
                    title="Montrer dans l’Explorateur"
                    onclick={() => void montrer(r.ligne)}
                  >
                    ↗
                  </button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </Panneau>
{:else if espace.oubliee}
  <p class="discret" role="status">
    La fenêtre est restée cachée un moment : l’analyse a été effacée pour rendre sa mémoire au PC. Relance-la quand tu veux.
  </p>
{:else if espace.disques !== null && !espace.erreur}
  <p class="discret">Choisis ce que tu veux analyser.</p>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .jauge {
    flex: 1;
    min-width: 0;
  }

  small {
    color: var(--texte-2);
    font-size: 12px;
  }

  .attention {
    color: var(--orange);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 14px;
  }

  .defile {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th {
    padding: 0 10px 6px 0;
    border-bottom: 1px solid var(--ligne);
    text-align: left;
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
    padding: 0 10px 0 0;
    border-bottom: 1px solid var(--ligne);
  }

  .nombre {
    text-align: right;
    white-space: nowrap;
  }

  td.nombre {
    color: var(--texte-2);
    font: 400 12px var(--police-code);
  }

  td.forte {
    color: var(--texte);
  }

  .nom {
    position: relative;
    width: 100%;
    max-width: 0;
    padding-left: calc(var(--niveau) * 18px);
  }

  /* La part du dossier qui le contient, en fond de ligne. */
  .part {
    position: absolute;
    inset: 3px 10px 3px calc(var(--niveau) * 18px);
    pointer-events: none;
  }

  .part i {
    display: block;
    height: 100%;
    background: color-mix(in srgb, var(--bleu) 22%, transparent);
  }

  .ouvrir,
  .feuille {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 30px;
    padding: 4px 8px;
    border: 0;
    background: none;
    color: var(--texte);
    font: 500 13px var(--police);
    text-align: left;
  }

  .ouvrir {
    cursor: pointer;
  }

  .feuille {
    padding-left: 26px;
  }

  .texte {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .reuni {
    /* La dernière lettre penchée dépasse sa boîte. */
    padding-right: 3px;
    color: var(--texte-2);
    font-style: italic;
  }

  .fleche {
    flex: none;
    width: 10px;
    color: var(--cyan);
  }

  .ouverte {
    transform: rotate(90deg);
  }

  .montrer {
    padding: 4px 8px;
    border: 0;
    background: none;
    color: var(--cyan);
    font-size: 14px;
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
</style>
