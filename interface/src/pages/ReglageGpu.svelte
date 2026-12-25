<!--
  « Réglage GPU » : l'assistant, les curseurs (puissance, plafond, décalages), les profils nommés, le retour d'origine
  et les incidents du pilote. Rien n'est envoyé à la carte sans confirmation.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, SousOnglets, messageErreur } from 'aria-interface';
  import { interruption } from '../interruption.svelte';
  import Assistant from './Assistant.svelte';
  import Ventilation from './Ventilation.svelte';
  import {
    appliquerLeReglageGpu,
    enregistrerLEquilibreGpu,
    enregistrerUnProfilGpu,
    etatDuReglageGpu,
    noterUnIncident,
    oublierLeReglageGpu,
    rapportDesIncidents,
    reparerLaTacheGpu,
    reprendreApresInterruption,
    revenirAuReglageDOrigine,
    supprimerUnProfilGpu,
    type EtatGpu,
    type VueReglage,
  } from '../api';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

  const onglets = [
    { id: 'assistant', titre: 'Assistant' },
    { id: 'curseurs', titre: 'Curseurs' },
    { id: 'profils', titre: 'Mes profils' },
    { id: 'gardefou', titre: 'Garde-fou' },
    { id: 'ventilateur', titre: 'Ventilateur' },
  ];
  let onglet = $state('assistant');
  // Les curseurs restent verrouillés tant que les risques ne sont pas pris à son compte, à chaque ouverture de l'appli.
  let accepte = $state(false);

  let vue = $state<VueReglage | null>(null);
  let erreur = $state('');
  let enCours = $state(false);
  let confirmer = $state<'appliquer' | 'origine' | null>(null);
  let nom = $state('');
  let aSupprimer = $state<string | null>(null);

  let puissance = $state(0);
  let plafonne = $state(false);
  let plafond = $state(0);
  let coeur = $state(0);
  let memoire = $state(0);
  let auDemarrage = $state(false);

  const cible: EtatGpu = $derived({
    puissanceMw: puissance * 1000,
    plafondMhz: plafonne ? plafond : 0,
    decalageCoeur: coeur,
    decalageMemoire: memoire,
    auDemarrage,
  });
  const memes = (a: EtatGpu, b: EtatGpu) =>
    a.puissanceMw === b.puissanceMw &&
    a.plafondMhz === b.plafondMhz &&
    a.decalageCoeur === b.decalageCoeur &&
    a.decalageMemoire === b.decalageMemoire;
  const change = $derived(vue !== null && (!memes(cible, vue.actuel) || cible.auDemarrage !== vue.actuel.auDemarrage));
  const usineW = $derived((vue?.bornes.puissanceUsineMw ?? 0) / 1000);

  const signe = (v: number) => `${v > 0 ? '+' : ''}${v} MHz`;
  const cap = (e: EtatGpu) => (e.plafondMhz === 0 ? 'Aucun' : `${e.plafondMhz} MHz`);
  const lignes = $derived(
    vue
      ? [
          { nom: 'Limite de puissance', avant: `${vue.actuel.puissanceMw / 1000} W`, apres: `${puissance} W` },
          { nom: 'Plafond de fréquence', avant: cap(vue.actuel), apres: cap(cible) },
          { nom: 'Décalage GPU', avant: signe(vue.actuel.decalageCoeur), apres: signe(coeur) },
          { nom: 'Décalage mémoire', avant: signe(vue.actuel.decalageMemoire), apres: signe(memoire) },
          { nom: 'Au démarrage de Windows', avant: vue.actuel.auDemarrage ? 'Oui' : 'Non', apres: auDemarrage ? 'Oui' : 'Non' },
        ]
      : [],
  );

  function placer(e: EtatGpu) {
    if (!vue) return;
    puissance = Math.round(e.puissanceMw / 1000);
    plafonne = e.plafondMhz !== 0;
    plafond = e.plafondMhz !== 0 ? e.plafondMhz : vue.bornes.frequenceMax;
    coeur = e.decalageCoeur;
    memoire = e.decalageMemoire;
  }

  async function lire() {
    enCours = true;
    try {
      vue = await etatDuReglageGpu();
      erreur = '';
      placer(vue.actuel);
      auDemarrage = vue.actuel.auDemarrage;
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      enCours = false;
    }
  }

  async function agir(action: () => Promise<void>, fait: string) {
    confirmer = null;
    signaler('');
    enCours = true;
    let refus = '';
    try {
      await action();
    } catch (e) {
      refus = messageErreur(e);
    } finally {
      enCours = false;
    }
    await lire();
    // Après un refus aussi, on dit ce qui est lu sur la carte : un échec tardif (la tâche) peut suivre une écriture.
    const lu = vue ? ` Sur la carte : ${vue.actuelTexte}.` : '';
    signaler(`${refus || fait}${lu}`, refus !== '');
  }

  // Ce que la personne faisait pendant chaque incident : le texte saisi, par repère d'incident, tant qu'il n'est pas gardé.
  let notes = $state<Record<string, string>>({});

  async function copierLeRapport() {
    signaler('');
    enCours = true;
    try {
      await navigator.clipboard.writeText(await rapportDesIncidents());
      signaler('Rapport copié : colle-le dans une IA ou envoie-le à quelqu’un. Rien d’identifiant n’y figure.');
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
  }

  let reprise = $state('');
  async function reprendre(remettre: boolean) {
    reprise = '';
    enCours = true;
    try {
      await reprendreApresInterruption(remettre);
      reprise = remettre ? 'Réglage d’avant remis.' : 'La carte reste comme elle est.';
    } catch (e) {
      reprise = messageErreur(e);
    } finally {
      enCours = false;
    }
    await interruption.lire();
    if (onglet !== 'assistant') await lire();
  }

  // La proposition se relit à chaque onglet : l'assistant a pu s'arrêter entre-temps.
  $effect(() => {
    if (onglet !== '') void interruption.lire();
  });

  // La carte se relit en quittant l'assistant, qui a pu la régler ; pas entre les autres onglets, pour garder les
  // curseurs tels qu'on les a placés.
  let precedent = 'assistant';
  $effect(() => {
    const courant = onglet;
    if (precedent === 'assistant' && courant !== 'assistant') void lire();
    precedent = courant;
  });
</script>

<h1>Réglage GPU</h1>
<p class="sous-titre">Puissance et fréquences de ta carte, avec retour arrière.</p>

{#if interruption.vue}
  <ASavoir titre="Assistant interrompu">
    L’assistant{interruption.vue.quand ? ` commencé le ${interruption.vue.quand}` : ''} n’est pas allé au bout. Avant lui, ta
    carte était réglée ainsi : <strong>{interruption.vue.avant}</strong>.
    <div class="actions">
      <Bouton petit genre="discret" desactive={enCours} onclick={() => void reprendre(false)}>Laisser la carte comme ça</Bouton>
      <Bouton petit genre="principal" desactive={enCours} onclick={() => void reprendre(true)}>Remettre ce réglage</Bouton>
    </div>
  </ASavoir>
{/if}
{#if reprise}<p role="status">{reprise}</p>{/if}

<SousOnglets {onglets} bind:actif={onglet} />

{#if onglet === 'ventilateur'}
  <ASavoir>
    Choisis une courbe toute faite ou dessine la tienne : Aria Cockpit la tient tant qu’il tourne, et le pilote NVIDIA
    reprend la main dès qu’il se ferme.
  </ASavoir>
{:else}
  <ASavoir>
    Par l’interface officielle du pilote NVIDIA. Le pilote garde la main sur la tension : le matériel ne risque rien, au
    pire un jeu ou le pilote plante. Un réglage non gardé au démarrage disparaît au redémarrage.
  </ASavoir>
{/if}

{#if onglet === 'assistant'}
  <Assistant />
{:else if onglet === 'ventilateur'}
  <Ventilation partie="page" {signaler} />
{:else if erreur}
  <ASavoir titre="Indisponible">{erreur}</ASavoir>
{:else if vue === null}
  <p class="discret">Lecture de la carte…</p>
{:else}
  {#if vue.autreCarte !== null}
    <ASavoir titre="Carte changée">
      Le réglage noté valait pour « {vue.autreCarte} » : il n’est pas appliqué à celle-ci.
      <Bouton petit desactive={enCours} onclick={() => void agir(oublierLeReglageGpu, 'Réglage oublié.')}>
        Oublier ce réglage
      </Bouton>
    </ASavoir>
  {/if}
  {#if vue.tacheAReparer !== null}
    <ASavoir titre="Au démarrage">
      {vue.tacheAReparer}
      <Bouton petit desactive={enCours} onclick={() => void agir(reparerLaTacheGpu, 'Tâche recréée.')}>Mettre à jour</Bouton>
    </ASavoir>
  {/if}
  {#if vue.conseil !== null}
    <ASavoir titre="Incidents du pilote">{vue.conseil}</ASavoir>
  {/if}
  {#if vue.nvidiaApp !== null && onglet === 'curseurs'}
    <ASavoir titre="NVIDIA App">
      {vue.nvidiaApp}. Il se superpose à ton réglage : désactive-le dans NVIDIA App avant de mesurer ou de régler, sinon les
      résultats ne sont pas ceux de ta carte seule.
    </ASavoir>
  {/if}

  {#if onglet === 'curseurs'}
  <Panneau titre={vue.identite.nom}>
    <p>Sur la carte : <strong>{vue.actuelTexte}</strong></p>
    {#if vue.origineTexte !== null}
      <p class="discret">D’origine : {vue.origineTexte}</p>
      <div class="actions">
        <Bouton desactive={enCours} onclick={() => (confirmer = 'origine')}>Revenir d’origine</Bouton>
      </div>
    {/if}
  </Panneau>

  <ASavoir titre="Attention">
    Les curseurs sont à tes risques et périls : un réglage trop poussé peut faire planter le jeu, le pilote ou le PC, et te
    faire perdre un travail non enregistré. Mieux vaut passer par l’assistant, qui mesure et vérifie la stabilité.
    <label class="case">
      <input type="checkbox" bind:checked={accepte} />
      <span>J’ai pris connaissance des risques et je règle ma carte moi-même</span>
    </label>
  </ASavoir>

  <Panneau titre="Réglage manuel" accentue>
    <fieldset disabled={!accepte}>
    <label>
      <span>Limite de puissance</span>
      <output>{puissance} W{usineW > 0 ? ` · ${Math.round((puissance * 100) / usineW)} % de l’usine` : ''}</output>
      <input
        type="range"
        bind:value={puissance}
        min={Math.ceil(vue.bornes.puissanceMinMw / 1000)}
        max={Math.floor(vue.bornes.puissanceMaxMw / 1000)}
        disabled={!vue.bornes.puissanceReglable}
      />
    </label>
    <label class="case">
      <input type="checkbox" bind:checked={plafonne} disabled={!vue.bornes.plafondPossible} />
      <span>Plafonner la fréquence{vue.bornes.plafondPossible ? '' : ' (il faut une RTX 20 ou plus récente)'}</span>
    </label>
    <label>
      <span>Plafond de fréquence</span>
      <output>{plafonne ? `${plafond} MHz` : 'Aucun plafond'}</output>
      <input
        type="range"
        bind:value={plafond}
        min={vue.bornes.frequenceMin + 1}
        max={vue.bornes.frequenceMax}
        step="15"
        disabled={!plafonne}
      />
    </label>
    <label>
      <span>Décalage GPU</span>
      <output>{signe(coeur)}</output>
      <input
        type="range"
        bind:value={coeur}
        min={vue.bornes.coeurMin}
        max={vue.bornes.coeurMax}
        step="15"
        disabled={vue.bornes.coeurMin === vue.bornes.coeurMax}
      />
    </label>
    <label>
      <span>Décalage mémoire</span>
      <output>{signe(memoire)}</output>
      <input
        type="range"
        bind:value={memoire}
        min={vue.bornes.memoireMin}
        max={vue.bornes.memoireMax}
        step="50"
        disabled={vue.bornes.memoireMin === vue.bornes.memoireMax}
      />
    </label>
    <label class="case">
      <input
        type="checkbox"
        bind:checked={auDemarrage}
        disabled={vue.demarrageImpossible !== null && !vue.actuel.auDemarrage}
      />
      <span>Garder au démarrage de Windows</span>
    </label>
    {#if vue.demarrageImpossible !== null}<p class="discret">{vue.demarrageImpossible}</p>{/if}
    <div class="actions">
      <Bouton genre="discret" desactive={enCours || !change} onclick={() => vue && (placer(vue.actuel), (auDemarrage = vue.actuel.auDemarrage))}>
        Remettre les curseurs
      </Bouton>
      <Bouton genre="principal" desactive={!accepte || enCours || !change} onclick={() => (confirmer = 'appliquer')}>
        Appliquer
      </Bouton>
    </div>
    </fieldset>
  </Panneau>
  {:else if onglet === 'profils'}
  {#if vue.resultatAEnregistrer !== null}
    {@const resultat = vue.resultatAEnregistrer}
    <Panneau titre="Résultat de l’assistant à enregistrer" accentue>
      <div class="resultat">
        <span class="nom"><strong>{resultat.nom}</strong><small>{resultat.texte}</small><small>{resultat.details}</small></span>
        <Bouton
          genre="principal"
          desactive={enCours}
          onclick={() => void agir(enregistrerLEquilibreGpu, `« ${resultat.nom} » est dans tes profils.`)}
        >
          Enregistrer ce résultat
        </Bouton>
      </div>
    </Panneau>
  {/if}
  <Panneau titre="Mes profils">
    <div class="nommer">
      <label>
        <span>Nom du réglage affiché dans les curseurs</span>
        <input type="text" bind:value={nom} maxlength="60" />
      </label>
      <Bouton
        desactive={enCours || nom.trim() === ''}
        onclick={() => void agir(async () => (await enregistrerUnProfilGpu(nom, cible), (nom = ''), undefined), 'Profil enregistré.')}
      >
        Enregistrer
      </Bouton>
    </div>
    {#if vue.profils.length === 0}
      <p class="discret">Aucun profil pour cette carte.</p>
    {:else}
      <ul>
        {#each vue.profils as p (p.nom)}
          <li>
            <span class="nom"><strong>{p.nom}</strong><small>{p.texte}</small><small>{p.details}</small></span>
            <Bouton petit onclick={() => (placer(p.etat), (onglet = 'curseurs'))}>Dans les curseurs</Bouton>
            <Bouton petit genre="discret" desactive={enCours} onclick={() => (aSupprimer = p.nom)}>
              Supprimer
            </Bouton>
          </li>
        {/each}
      </ul>
    {/if}
  </Panneau>
  <Ventilation partie="courbes" {signaler} />

  {:else}
  <Panneau titre="Incidents du pilote (30 jours)">
    {#if vue.incidents.length === 0}
      <p class="discret">Aucun plantage du pilote noté par Windows.</p>
    {:else}
      <ul>
        {#each vue.incidents as i (i.cle)}
          <li class="incident">
            <span class="nom">
              <strong>{i.quand} · {i.genre}</strong>
              <small>{i.evenements} événement(s) · réglage en place : {i.reglage ?? 'inconnu (aucun réglage d’Aria noté avant)'}</small>
              <span class="nommer">
                <label>
                  <span>Ce que tu faisais</span>
                  <input
                    type="text"
                    maxlength="500"
                    placeholder="En jeu sur tel titre, IA locale, au repos…"
                    value={notes[i.cle] ?? i.note}
                    oninput={(e) => (notes[i.cle] = e.currentTarget.value)}
                  />
                </label>
                <Bouton
                  petit
                  desactive={enCours || (notes[i.cle] ?? i.note) === i.note}
                  onclick={() => void agir(() => noterUnIncident(i.cle, notes[i.cle] ?? ''), 'Note gardée.')}
                >
                  Noter
                </Bouton>
              </span>
            </span>
          </li>
        {/each}
      </ul>
      <div class="actions">
        <Bouton desactive={enCours} onclick={() => void copierLeRapport()}>Copier le rapport</Bouton>
      </div>
      <p class="discret">
        Le rapport décrit ta carte, le réglage en place, l’historique des réglages et chaque incident : fait pour être collé dans
        une IA, qui t’aidera à savoir si ton réglage est en cause. Ni nom de PC ni nom d’utilisateur n’y figurent.
      </p>
    {/if}
  </Panneau>
  {/if}
{/if}

{#if aSupprimer !== null}
  <Dialogue titre="Supprimer le profil ?" fermer={() => (aSupprimer = null)}>
    <p>« {aSupprimer} » est supprimé pour de bon. Le réglage en place sur la carte ne change pas.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aSupprimer = null)}>Annuler</Bouton>
      <Bouton
        genre="principal"
        onclick={() => {
          const nomChoisi = aSupprimer ?? '';
          aSupprimer = null;
          void agir(() => supprimerUnProfilGpu(nomChoisi), 'Profil supprimé.');
        }}
      >
        Supprimer
      </Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if confirmer === 'appliquer' && vue}
  <Dialogue titre="Appliquer le réglage GPU ?" fermer={() => (confirmer = null)}>
    <ul>
      {#each lignes as l (l.nom)}
        <li><span class="nom">{l.nom}</span><span class="valeurs">{l.avant} → <strong>{l.apres}</strong></span></li>
      {/each}
    </ul>
    <p>Un réglage trop poussé peut faire planter un jeu ou le pilote (écran noir quelques secondes).</p>
    {#if usineW > 0 && puissance > usineW}
      <p>
        Puissance au-dessus de la valeur d’usine ({puissance} W au lieu de {usineW} W) : vérifie ton alimentation et que le
        câble de la carte est enfoncé à fond.
      </p>
    {/if}
    {#if memoire > 1000}
      <p>Mémoire au-delà de +1000 MHz : trop poussée, elle ne plante pas mais devient plus lente.</p>
    {/if}
    {#if auDemarrage && !vue.actuel.auDemarrage}
      <p>
        « Garder au démarrage » crée une tâche planifiée : Aria Cockpit se lancera en silence, en administrateur, à chaque
        ouverture de session pour reposer ce réglage.
      </p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = null)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void agir(() => appliquerLeReglageGpu(cible), 'Réglage appliqué.')}>Appliquer</Bouton>
    {/snippet}
  </Dialogue>
{:else if confirmer === 'origine' && vue}
  <Dialogue titre="Revenir d’origine ?" fermer={() => (confirmer = null)}>
    <p>La carte retrouve ses valeurs d’usine : {vue.origineTexte}. La tâche de démarrage est supprimée.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = null)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void agir(revenirAuReglageDOrigine, 'Réglage d’origine remis.')}>
        Revenir d’origine
      </Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  label {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 10px;
    margin-bottom: 12px;
  }

  label input[type='range'],
  label input[type='text'] {
    grid-column: 1 / -1;
    width: 100%;
  }

  label.case {
    display: flex;
    align-items: center;
  }

  output {
    font: 400 12px var(--police-code);
  }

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

  .nom {
    flex: 1;
    min-width: 0;
  }

  small {
    display: block;
    color: var(--texte-2);
    font-size: 12px;
  }

  .resultat {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }

  .valeurs {
    font: 400 12px var(--police-code);
  }

  .nommer {
    display: flex;
    align-items: flex-end;
    gap: 14px;
  }

  .nommer label {
    flex: 1;
  }

  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 12px;
  }
</style>
