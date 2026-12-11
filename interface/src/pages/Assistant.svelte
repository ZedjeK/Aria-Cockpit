<!--
  L'assistant : Équilibre, Économie et Performance. La page montre l'écran que Rust lui donne et renvoie le bouton
  choisi ; elle ne décide de rien.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, messageErreur } from 'aria-interface';
  import {
    arreterLaMesure,
    commencerLAssistant,
    etatDeLAssistant,
    repondreALAssistant,
    type Choix,
    type Objectif,
    type VueAssistant,
  } from '../api';
  import { interruption } from '../interruption.svelte';

  /** Entre deux lectures pendant que l'assistant travaille, en millisecondes. */
  const RELECTURE = 500;

  let vue = $state<VueAssistant | null>(null);
  let erreur = $state('');
  let aCommencer = $state<Objectif | null>(null);
  let aGarder = $state(false);
  let envoi = $state(false);
  let enLecture = false;

  async function lire() {
    if (enLecture) return;
    enLecture = true;
    const travaillait = vue?.enCours ?? false;
    try {
      vue = await etatDeLAssistant();
      // L'assistant vient de finir : la carte n'a peut-être pas retrouvé son réglage.
      if (travaillait && !vue.enCours) await interruption.lire();
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      enLecture = false;
    }
  }

  $effect(() => {
    void lire();
    const minuterie = setInterval(() => {
      if (vue?.enCours) void lire();
    }, RELECTURE);
    return () => clearInterval(minuterie);
  });

  async function commencer(objectif: Objectif) {
    aCommencer = null;
    erreur = '';
    envoi = true;
    try {
      await commencerLAssistant(objectif);
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      envoi = false;
    }
    await lire();
  }

  async function repondre(choix: Choix) {
    if (!vue) return;
    aGarder = false;
    erreur = '';
    envoi = true;
    try {
      await repondreALAssistant(vue.numero, choix);
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      envoi = false;
    }
    await lire();
  }

  const noms: Record<Objectif, string> = { equilibre: 'Équilibre', economie: 'Économie', performance: 'Performance' };
  const modes = $derived(
    (['equilibre', 'economie', 'performance'] as const).map((id) => ({
      id,
      titre: noms[id],
      ouvert: id === 'equilibre' || (vue?.equilibre?.debloque ?? false),
      texte:
        id === 'equilibre'
          ? 'Les mêmes images par seconde avec moins de watts. À faire en premier : il débloque les deux autres.'
          : id === 'economie'
            ? 'Part d’Équilibre et baisse palier par palier. À chaque fois, tu vois la perte et tu décides.'
            : 'Puissance au maximum, puis le plus haut palier stable. L’avis d’Aria dit si le gain vaut les watts.',
    })),
  );

  const etapes = $derived.by(() => {
    if (!vue || aCommencer === null) return [];
    const sansPlafond = vue.carte.sansPlafond;
    if (aCommencer === 'equilibre') {
      return [
        'Mesure de départ aux valeurs d’usine, 3 minutes de banc d’essai.',
        sansPlafond
          ? 'Limite de puissance calée sur la consommation mesurée, puis décalage GPU palier par palier.'
          : 'Carte plafonnée à sa fréquence haute habituelle, puis décalage GPU palier par palier (+100, +30, +15).',
        'Chaque palier : 1 minute de calcul vérifié, puis 2 minutes de banc.',
        'Mémoire vidéo : référence, puis +250 à +1000 MHz.',
        'Validation de 15 minutes, puis tu choisis de garder ou d’annuler. Environ 45 minutes en tout.',
      ];
    }
    if (aCommencer === 'economie') {
      return [
        'Départ : le résultat d’Équilibre.',
        sansPlafond
          ? 'La limite de puissance baisse palier par palier, jusqu’à 60 % de la valeur d’usine au plus bas.'
          : 'Le plafond de fréquence baisse palier par palier, de 15 % au plus ; la limite de puissance ensuite, si tu veux.',
        'À chaque palier, tu vois la perte mesurée et c’est toi qui juges.',
        'À la fin, tu choisis de garder ou d’annuler.',
      ];
    }
    return [
      `Courbe d’usine sans plafond, puissance au maximum (${vue.carte.puissanceMaxW} W) : 1 minute de calcul vérifié et 3 minutes de banc.`,
      'Décalage GPU palier par palier (+60, +30, +15), jusqu’au plus haut palier stable.',
      'À la fin, l’avis d’Aria met les images gagnées en regard des watts et des degrés en plus.',
    ];
  });

  const restant = $derived.by(() => {
    if (!vue || vue.faites === null || vue.prevues === null) return '';
    const secondes = Math.max(0, vue.prevues - vue.faites);
    return `${Math.floor(secondes / 60)}:${String(secondes % 60).padStart(2, '0')}`;
  });
</script>

{#if erreur}
  <ASavoir titre="À savoir">{erreur}</ASavoir>
{/if}

{#if vue === null}
  <p class="discret">Lecture de la carte…</p>
{:else if vue.enCours}
  {#if vue.ecran === null}
    <p class="discret">Préparation…</p>
  {:else}
    {@const ecran = vue.ecran}
    <Panneau titre={ecran.titre} accentue>
      <p class="grand" role="status">{ecran.texte}</p>
      {#if ecran.detail}<p class="detail">{ecran.detail}</p>{/if}

      {#if ecran.vue === 'mesure' && vue.faites !== null && vue.prevues !== null}
        <progress max={vue.prevues} value={vue.faites} aria-label="Avancement de la mesure"></progress>
        <p class="discret">{restant} restantes</p>
      {/if}

      {#each ecran.alertes as a (a.titre)}
        <ASavoir titre={a.titre}>{a.detail} {a.conseil}</ASavoir>
      {/each}

      {#if ecran.avis}
        <ASavoir titre={ecran.avis.titre}>
          {#each ecran.avis.details as ligne, rang (rang)}<span class="ligne">{ligne}</span>{/each}
        </ASavoir>
      {/if}

      {#if ecran.tuiles.length > 0}
        <dl>
          {#each ecran.tuiles as t (t.titre)}
            <div>
              <dt>{t.titre}</dt>
              <dd>{t.valeur} <small>{t.unite}</small></dd>
              <dd class="note">{t.note}</dd>
            </div>
          {/each}
        </dl>
      {/if}

      <div class="actions">
        {#if ecran.vue === 'mesure'}
          <Bouton genre="discret" onclick={() => void arreterLaMesure().then(lire)}>Arrêter la mesure</Bouton>
        {/if}
        {#each ecran.boutons as b (b.choix)}
          <Bouton
            genre={b.principal && ecran.vue !== 'mesure' ? 'principal' : 'discret'}
            desactive={envoi}
            onclick={() => (b.choix === 'garderAuDemarrage' ? (aGarder = true) : void repondre(b.choix))}
          >
            {b.libelle}
          </Bouton>
        {/each}
      </div>
    </Panneau>
  {/if}
{:else if vue.indisponible !== null}
  <ASavoir titre="Indisponible">{vue.indisponible}</ASavoir>
{:else}
  <ASavoir titre="Avant de commencer">
    Aria vérifie qu’aucun overclock de NVIDIA App ne fausse la mesure et que la mémoire vidéo est libre. Le banc d’essai
    s’ouvre en plein écran à chaque mesure : laisse le PC travailler, sans jeu ni IA locale.
  </ASavoir>
  {#if vue.surBatterie}
    <ASavoir titre="Sur batterie">La carte y est bridée et les mesures seraient faussées : branche le PC.</ASavoir>
  {/if}
  {#if vue.equilibre !== null}<p>{vue.equilibre.texte}</p>{/if}
  {#each modes as m (m.id)}
    <Panneau titre={m.titre} accentue={m.id === 'equilibre'}>
      <p>{m.texte}</p>
      {#if interruption.vue !== null}
        <p class="discret">Réponds d’abord à la proposition en haut de la page.</p>
      {:else if !m.ouvert}
        <p class="discret">Fais d’abord Équilibre.</p>
      {/if}
      <div class="actions">
        <Bouton
          genre={m.id === 'equilibre' ? 'principal' : 'discret'}
          desactive={envoi || !m.ouvert || interruption.vue !== null}
          onclick={() => (aCommencer = m.id)}
        >
          Commencer {m.titre}
        </Bouton>
      </div>
    </Panneau>
  {/each}
{/if}

{#if aCommencer !== null && vue}
  {@const objectif = aCommencer}
  <Dialogue titre={`Assistant ${noms[objectif]}`} fermer={() => (aCommencer = null)}>
    <ol>
      {#each etapes as etape, rang (rang)}<li>{etape}</li>{/each}
    </ol>
    <p>
      Un palier trop poussé peut faire planter le banc ou le pilote (écran noir quelques secondes). Chaque palier s’efface au
      redémarrage.
    </p>
    {#if objectif === 'performance' && vue.carte.puissanceMaxW > vue.carte.puissanceUsineW}
      <p>
        La carte pourra consommer jusqu’à {vue.carte.puissanceMaxW} W au lieu de {vue.carte.puissanceUsineW} W : vérifie ton
        alimentation et que le câble de la carte est enfoncé à fond.
      </p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aCommencer = null)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void commencer(objectif)}>Commencer</Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if aGarder && vue?.ecran}
  <Dialogue titre="Garder au démarrage ?" fermer={() => (aGarder = false)}>
    <p>
      La tâche planifiée « Aria Cockpit\Profil GPU » reposera ce réglage à chaque ouverture de session, avec les droits
      administrateur, sans fenêtre. « Revenir d’origine » la supprime.
    </p>
    {#if vue.ecran.boutons.some((b) => b.choix === 'valider')}
      <p>Ce réglage n’a pas passé la validation de 15 minutes : le garder au démarrage sans l’avoir validé est plus risqué.</p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aGarder = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void repondre('garderAuDemarrage')}>Garder</Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  .grand {
    font-size: 16px;
    font-weight: 700;
  }

  .detail {
    white-space: pre-line;
  }

  .ligne {
    display: block;
  }

  progress {
    width: 100%;
  }

  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 10px;
    margin: 12px 0;
  }

  dl div {
    padding: 10px 12px;
    border: 1px solid var(--ligne);
  }

  dt {
    color: var(--texte-2);
    font-size: 11px;
    text-transform: uppercase;
  }

  dd {
    margin: 4px 0 0;
    font: 700 18px var(--police-code);
  }

  dd small {
    font-size: 12px;
    font-weight: 400;
  }

  dd.note {
    color: var(--texte-2);
    font: 400 11px var(--police-code);
  }

  ol {
    padding-left: 18px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 12px;
  }
</style>
