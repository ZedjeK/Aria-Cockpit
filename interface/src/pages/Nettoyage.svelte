<!--
  Le nettoyage : l'analyse de l'espace récupérable ne touche à rien ; seuls les éléments cochés sont nettoyés, après
  une confirmation qui dit ce que chacun implique. La page ne donne à Rust que des genres : il relit tout au moment d'agir.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, messageErreur, octetsLisibles } from 'aria-interface';
  import {
    analyserLeNettoyage,
    nettoyerLePc,
    type BilanNettoyage,
    type ElementNettoyage,
    type GenreNettoyage,
  } from '../api';

  let elements = $state<ElementNettoyage[] | null>(null);
  let coches = $state<Record<string, boolean>>({});
  let erreur = $state('');
  let analyse = $state(false);
  let enCours = $state(false);
  let confirmer = $state(false);
  let bilan = $state<BilanNettoyage | null>(null);
  let analyseA = $state('');

  const aNettoyer = $derived((elements ?? []).filter((e) => e.octets !== 0));
  const vides = $derived((elements ?? []).filter((e) => e.octets === 0));
  const recommandes = $derived(aNettoyer.filter((e) => e.parDefaut));
  const surDemande = $derived(aNettoyer.filter((e) => !e.parDefaut));
  const choisis = $derived(aNettoyer.filter((e) => coches[e.genre] === true));
  // Les caches anciens font partie de « tous les caches » : choisis ensemble, ils ne sont comptés qu'une fois.
  const recuperable = $derived(
    choisis
      .filter((e) => !(e.genre === 'cachesAnciens' && choisis.some((c) => c.genre === 'caches')))
      .reduce((somme, e) => somme + (e.octets ?? 0), 0),
  );
  const inconnu = $derived(choisis.some((e) => e.octets === null));
  const avertissements = $derived(choisis.filter((e) => e.avertissement !== null));

  async function analyser() {
    analyse = true;
    erreur = '';
    bilan = null;
    try {
      const lue = await analyserLeNettoyage();
      elements = lue.elements;
      coches = Object.fromEntries(lue.elements.filter((e) => e.octets !== 0).map((e) => [e.genre, e.parDefaut]));
      const maintenant = new Date();
      analyseA = `${String(maintenant.getHours()).padStart(2, '0')}:${String(maintenant.getMinutes()).padStart(2, '0')}`;
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      analyse = false;
    }
  }

  async function nettoyer() {
    confirmer = false;
    enCours = true;
    erreur = '';
    try {
      bilan = await nettoyerLePc(choisis.map((e) => e.genre as GenreNettoyage));
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      enCours = false;
    }
    // Ce qui est resté se relit : la liste ne doit pas montrer ce qui vient de partir.
    if (bilan !== null) {
      const resultats = bilan;
      await analyser();
      bilan = resultats;
    }
  }

  const tout = (valeur: boolean) => {
    for (const e of aNettoyer) coches[e.genre] = valeur;
  };

  const STATUT = { fait: 'nettoyé', enPartie: 'en partie', echec: 'échec' } as const;

  $effect(() => {
    void analyser();
  });
</script>

<h1>Nettoyage</h1>
<p class="sous-titre">Libère de la place sans toucher à tes fichiers : seul ce que tu coches est nettoyé.</p>

{#if erreur}
  <ASavoir titre="Nettoyage impossible">{erreur}</ASavoir>
{/if}

{#if bilan}
  <Panneau titre={`Nettoyage terminé : ${octetsLisibles(bilan.liberes)} libérés`} accentue>
    <ul>
      {#each bilan.resultats as r (r.genre)}
        <li>
          <span class="nom">
            <strong>{r.titre}</strong>
            <small>
              {STATUT[r.statut]} · {octetsLisibles(r.liberes)} libérés{r.fichiers > 0 ? ` · ${r.fichiers} fichier(s)` : ''}{r.ignores > 0
                ? ` · ${r.ignores} ignoré(s) (en cours d’utilisation)`
                : ''}
            </small>
            {#if r.erreur}<small class="refus">{r.erreur}</small>{/if}
          </span>
        </li>
      {/each}
    </ul>
    {#if bilan.rapport}<p class="discret">Rapport gardé dans Rapports : {bilan.rapport}</p>{/if}
  </Panneau>
{/if}

{#if elements === null}
  <p class="discret">{analyse ? 'Calcul de la taille des fichiers récupérables (lecture seule)…' : ''}</p>
{:else}
  <p class="discret" role="status">
    Analysé à {analyseA} · rien n’est supprimé tant que tu ne cliques pas sur « Nettoyer ».
  </p>

  {#if aNettoyer.length === 0}
    <Panneau titre="Rien à nettoyer"><p>Tout est déjà propre.</p></Panneau>
  {:else}
    {#each [{ titre: 'Recommandé', liste: recommandes }, { titre: 'À la demande', liste: surDemande }] as groupe (groupe.titre)}
      {#if groupe.liste.length > 0}
        <Panneau titre={groupe.titre}>
          <ul>
            {#each groupe.liste as e (e.genre)}
              <li>
                <label class="case">
                  <input type="checkbox" bind:checked={coches[e.genre]} disabled={enCours} />
                  <span class="nom">
                    <strong>{e.titre}</strong>
                    <span class="taille">{e.octets === null ? 'taille connue après nettoyage' : octetsLisibles(e.octets)}</span>
                    {#if e.long}<span class="marque">plusieurs minutes</span>{/if}
                    <small>{e.description}</small>
                    {#if e.avertissement}<small class="attention">{e.avertissement}</small>{/if}
                  </span>
                </label>
              </li>
            {/each}
          </ul>
        </Panneau>
      {/if}
    {/each}

    <div class="actions">
      <span class="discret">
        {#if choisis.length === 0}
          Aucun élément sélectionné
        {:else}
          {choisis.length} élément{choisis.length > 1 ? 's' : ''} · {inconnu ? 'au moins ' : ''}{octetsLisibles(recuperable)} récupérables
        {/if}
      </span>
      <Bouton genre="discret" desactive={enCours || analyse} onclick={() => tout(true)}>Tout cocher</Bouton>
      <Bouton genre="discret" desactive={enCours || analyse} onclick={() => tout(false)}>Tout décocher</Bouton>
      <Bouton genre="discret" desactive={enCours || analyse} onclick={() => void analyser()}>Analyser de nouveau</Bouton>
      <Bouton genre="principal" desactive={enCours || analyse || choisis.length === 0} onclick={() => (confirmer = true)}>
        {enCours ? 'Nettoyage en cours…' : `Nettoyer la sélection (${choisis.length})`}
      </Bouton>
    </div>
  {/if}

  {#if vides.length > 0}
    <Panneau titre={`Déjà propres (${vides.length})`}>
      <ul>
        {#each vides as e (e.genre)}<li><span class="nom">{e.titre}<small>rien à nettoyer</small></span></li>{/each}
      </ul>
    </Panneau>
  {/if}
{/if}

{#if confirmer}
  <Dialogue titre="Nettoyer ces éléments ?" fermer={() => (confirmer = false)}>
    <ul>
      {#each choisis as e (e.genre)}
        <li>
          <span class="nom">{e.titre}</span>
          <span class="valeurs">{e.octets === null ? 'taille connue après' : octetsLisibles(e.octets)}</span>
        </li>
      {/each}
    </ul>
    <p>Ce qui est supprimé ne passe pas par la corbeille et ne se remet pas. Un fichier en cours d’utilisation est ignoré.</p>
    {#each avertissements as e (e.genre)}
      <p><strong>{e.titre} :</strong> {e.avertissement}</p>
    {/each}
    {#if choisis.some((e) => e.long)}
      <p>Certains éléments peuvent prendre plusieurs minutes : la fenêtre reste utilisable, la progression est en bas.</p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void nettoyer()}>Nettoyer</Bouton>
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
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .case {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    width: 100%;
    cursor: pointer;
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

  small.attention {
    color: var(--orange);
  }

  small.refus {
    color: var(--rouge);
  }

  .taille,
  .valeurs {
    margin-left: 8px;
    font: 400 12px var(--police-code);
  }

  .marque {
    margin-left: 8px;
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cyan);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 14px;
    margin: 12px 0;
  }

  .actions > span {
    flex: 1;
  }
</style>
