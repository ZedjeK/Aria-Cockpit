<!--
  « Optimisation » : les réglages recommandés, par onglet. Rien n'est modifié sans cocher puis confirmer ; les valeurs
  d'avant sont sauvegardées et se remettent depuis « Restauration ».
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, SousOnglets, messageErreur } from 'aria-interface';
  import BilanReglages from '../Bilan.svelte';
  import { etat } from '../analyse.svelte';
  import { appliquerLesReglages, lireLaLimiteDeCharge, planDesReglages, type Bilan, type Reglage } from '../api';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

  const tousLesOnglets = [
    { id: 'Windows', titre: 'Windows' },
    { id: 'Battery', titre: 'Batterie' },
    { id: 'Nvidia', titre: 'NVIDIA' },
    { id: 'Privacy', titre: 'Confidentialité' },
    { id: 'Startup', titre: 'Démarrage' },
    { id: 'Apps', titre: 'Applis' },
  ];
  const commentaires: Record<string, string> = {
    Nvidia:
      'Le profil global du pilote : il vaut pour tous les jeux sans réglage propre. Ferme l’application NVIDIA avant d’appliquer, puis relis la page.',
    Battery: 'La limite de charge s’écrit dans le BIOS : elle reste après un redémarrage, et se défait ici.',
    Windows:
      'Aperçu : rien n’est modifié tant que tu n’as pas cliqué sur « Appliquer ». Une sauvegarde et un point de restauration sont créés avant toute modification.',
    Privacy:
      'Limite les données envoyées à Microsoft et les publicités de Windows, et arrête des services inutiles. Aucun gain d’images par seconde : c’est pour ta vie privée.',
    Startup:
      'Ce qui se lance avec Windows. Désactiver ne désinstalle rien, et se défait. Garde les utilitaires de tes pilotes (audio, souris, clavier, NVIDIA…).',
    Apps: 'Les applications installées d’office par Windows ou en promotion. Seules celles présentes sont listées ; la désinstallation ne concerne que ton compte.',
  };

  let onglet = $state('Windows');
  let plan = $state<Reglage[] | null>(null);
  let coches = $state<Record<string, boolean>>({});
  let enCours = $state(false);
  let confirmer = $state(false);
  let bilan = $state<Bilan | null>(null);

  // « Batterie » et « NVIDIA » n’apparaissent que si ce PC a de quoi les remplir.
  const onglets = $derived(
    tousLesOnglets.filter((o) => (o.id !== 'Battery' && o.id !== 'Nvidia') || plan?.some((r) => r.categorie === o.id)),
  );
  const lignes = $derived((plan ?? []).filter((r) => r.categorie === onglet));
  const proposes = $derived(lignes.filter((r) => r.aChanger));
  const autres = $derived(lignes.filter((r) => !r.aChanger));
  const choisis = $derived(proposes.filter((r) => coches[r.id]));
  const aLire = $derived(lignes.some((r) => r.aLire));

  async function lire() {
    enCours = true;
    try {
      const lu = await planDesReglages();
      coches = Object.fromEntries(lu.map((r) => [r.id, r.coche]));
      plan = lu;
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
  }

  // Seul ce clic fait demander l’accord de Windows ; « Mon PC » reprend ensuite la nouvelle analyse.
  async function lireLaLimite() {
    enCours = true;
    try {
      await lireLaLimiteDeCharge();
      await etat.analyser(false, signaler);
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
    await lire();
  }

  async function appliquer() {
    confirmer = false;
    const ids = choisis.map((r) => r.id);
    enCours = true;
    try {
      bilan = await appliquerLesReglages(ids);
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
    await lire();
  }

  $effect(() => {
    if (plan === null) void lire();
  });
</script>

<h1>Optimisation</h1>
<p class="sous-titre">Les réglages de ton PC, d’un coup, avec retour arrière.</p>

<SousOnglets {onglets} bind:actif={onglet} />
<ASavoir>{commentaires[onglet]}</ASavoir>

{#if bilan}<BilanReglages {bilan} />{/if}

{#if plan === null}
  <p class="discret">{enCours ? 'Lecture des réglages…' : 'Réglages non lus.'}</p>
{:else}
  {#if proposes.length > 0}
    <Panneau titre="Changements proposés" accentue>
      <ul>
        {#each proposes as r (r.id)}
          <li>
            <label>
              <input type="checkbox" bind:checked={coches[r.id]} />
              <span class="nom">{r.nom}<small>{r.motif}</small></span>
              <span class="valeurs">{r.actuelle} → <strong>{r.cible}</strong></span>
            </label>
          </li>
        {/each}
      </ul>
    </Panneau>
  {:else if !aLire}
    <!-- Tant qu’une valeur n’a pas été lue, on ne peut pas dire que tout est bon. -->
    <ASavoir titre="Rien à changer">Tous les réglages de cet onglet sont déjà à la bonne valeur.</ASavoir>
  {/if}

  {#if autres.length > 0}
    <Panneau titre="Autres réglages">
      <ul>
        {#each autres as r (r.id)}
          <li class="ligne">
            <span class="nom">{r.nom}<small>{r.sansObjet ?? r.erreur ?? ''}</small></span>
            <span class="valeurs">{r.actuelle ?? 'sans objet'}</span>
          </li>
        {/each}
      </ul>
    </Panneau>
  {/if}
{/if}

<div class="actions">
  <Bouton desactive={enCours} onclick={lire}>Relire</Bouton>
  {#if aLire}
    <Bouton desactive={enCours} onclick={lireLaLimite}>Lire la limite de charge</Bouton>
  {/if}
  <Bouton genre="principal" desactive={enCours || choisis.length === 0} onclick={() => (confirmer = true)}>
    {onglet === 'Apps' ? 'Désinstaller' : 'Appliquer'} ({choisis.length})
  </Bouton>
</div>

{#if confirmer}
  <Dialogue titre={onglet === 'Apps' ? 'Désinstaller ces applications ?' : 'Appliquer ces réglages ?'} fermer={() => (confirmer = false)}>
    <ul>
      {#each choisis as r (r.id)}
        <li class="ligne">
          <span class="nom">{r.nom}{#if r.redemarrage}<small>après un redémarrage</small>{/if}</span>
          <span class="valeurs">{r.cible}</span>
        </li>
      {/each}
    </ul>
    <p>Les valeurs actuelles sont sauvegardées d’abord, avec un point de restauration Windows.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={appliquer}>{onglet === 'Apps' ? 'Désinstaller' : 'Appliquer'}</Bouton>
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
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  label,
  .ligne {
    display: flex;
    align-items: flex-start;
    gap: 10px;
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

  .valeurs {
    max-width: 38%;
    text-align: right;
    font: 400 12px var(--police-code);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 16px;
  }
</style>
