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
  /** La frise du parcours, dans l'ordre. */
  const PARCOURS = [
    ['controles', 'Contrôles'],
    ['depart', 'Départ'],
    ['paliers', 'Paliers GPU'],
    ['memoire', 'Mémoire'],
    ['validation', 'Validation'],
    ['fin', 'Résultat'],
  ] as const;

  let vue = $state<VueAssistant | null>(null);
  let erreur = $state('');
  let aCommencer = $state<Objectif | null>(null);
  let aGarder = $state(false);
  let envoi = $state(false);
  // Hors de l'état réactif : `lire` est appelée par un effet, qui se relancerait à chaque écran s'il en lisait un.
  let enLecture = false;
  let travaillait = false;

  async function lire() {
    if (enLecture) return;
    enLecture = true;
    try {
      const lue = await etatDeLAssistant();
      vue = lue;
      // L'assistant vient de finir : la carte n'a peut-être pas retrouvé son réglage.
      const fini = travaillait && !lue.enCours;
      travaillait = lue.enCours;
      if (fini) await interruption.lire();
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

  const rang = $derived(PARCOURS.findIndex(([id]) => id === vue?.ecran?.avancement));

  // Pendant un contrôle, la page est devant : Échap arrête la mesure, comme dans la fenêtre du banc.
  function auClavier(evenement: KeyboardEvent) {
    if (evenement.key === 'Escape' && vue?.enCours && vue.ecran?.vue === 'mesure' && !aGarder) {
      void arreterLaMesure().then(lire);
    }
  }

  const arrondi = (v: number | null | undefined) => (v === null || v === undefined ? '–' : String(Math.round(v)));

  const restant = $derived.by(() => {
    if (!vue || vue.faites === null || vue.prevues === null) return '';
    const secondes = Math.max(0, vue.prevues - vue.faites);
    return `${Math.floor(secondes / 60)}:${String(secondes % 60).padStart(2, '0')}`;
  });
</script>

<svelte:window onkeydown={auClavier} />

{#if erreur && !vue?.enCours}
  <ASavoir titre="À savoir">{erreur}</ASavoir>
{/if}

{#if vue === null}
  <p class="discret">Lecture de la carte…</p>
{:else if vue.enCours}
  <div class="essai">
    {#if vue.ecran === null}
      <p class="grand">Préparation…</p>
    {:else}
      {@const ecran = vue.ecran}
      <header>
        <div>
          <p class="surtitre">Assistant {ecran.mode}</p>
          <h2>{ecran.titre}</h2>
        </div>
        {#if ecran.vue === 'mesure'}
          <p class="consigne">Ne touche à rien : le PC ne fait que ça.</p>
        {/if}
      </header>

      <ol class="frise" aria-label="Parcours">
        {#each PARCOURS as [id, nom], i (id)}
          <li class:fait={i < rang} class:courant={i === rang} aria-current={i === rang ? 'step' : undefined}>{nom}</li>
        {/each}
      </ol>

      {#if erreur}<p class="refus" role="alert">{erreur}</p>{/if}

      <div class="colonnes">
        <section class="carte" aria-label="L’étape en cours">
          <p class="grand" role="status">{ecran.texte}</p>
          {#if ecran.detail}<p class="detail">{ecran.detail}</p>{/if}

          {#if ecran.vue === 'mesure' && vue.faites !== null && vue.prevues !== null}
            <p class="chrono">{restant}<small>restantes</small></p>
            <progress max={vue.prevues} value={vue.faites} aria-label="Avancement de la mesure"></progress>
            <dl class="jauges">
              <div><dt>Température</dt><dd>{arrondi(vue.direct?.temperature)}<small>°C</small></dd></div>
              <div><dt>Consommation</dt><dd>{arrondi(vue.direct?.watts)}<small>W</small></dd></div>
              <div><dt>Fréquence</dt><dd>{arrondi(vue.direct?.frequence)}<small>MHz</small></dd></div>
              <div><dt>Charge</dt><dd>{arrondi(vue.direct?.charge)}<small>%</small></dd></div>
            </dl>
          {/if}

          {#each ecran.alertes as a (a.titre)}
            <div class="alerte"><strong>{a.titre}</strong> {a.detail} {a.conseil}</div>
          {/each}

          {#if ecran.avis}
            <div class="alerte">
              <strong>{ecran.avis.titre}</strong>
              {#each ecran.avis.details as ligne, i (i)}<span class="ligne">{ligne}</span>{/each}
            </div>
          {/if}

          {#if ecran.tuiles.length > 0}
            <dl class="jauges">
              {#each ecran.tuiles as t (t.titre)}
                <div>
                  <dt>{t.titre}</dt>
                  <dd>{t.valeur}<small>{t.unite}</small></dd>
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
        </section>

        <section class="carte" aria-label="Résultats">
          <h3>Résultats</h3>
          {#if ecran.resultats.length === 0}
            <p class="discret">Chaque étape jugée s’ajoute ici.</p>
          {:else}
            <div class="defile">
              <table>
                <thead>
                  <tr><th>Étape</th><th>Réglage</th><th>Mesure</th><th>Conso.</th><th>Temp.</th><th>Verdict</th></tr>
                </thead>
                <tbody>
                  {#each ecran.resultats as l, i (i)}
                    <tr>
                      <td>{l.etape}</td>
                      <td class="chiffre">{l.reglage}</td>
                      <td class="chiffre court">{l.mesure}</td>
                      <td class="chiffre court">{l.watts}</td>
                      <td class="chiffre court">{l.temperature}</td>
                      <td><span class="verdict {l.ton}">{l.verdict}</span></td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </section>
      </div>
    {/if}
  </div>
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
  /* L'assistant en cours prend toute la fenêtre, sous les dialogues du socle (20). */
  .essai {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 18px;
    overflow: auto;
    padding: 26px 34px;
    background: var(--fond);
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: 30px;
  }

  h3 {
    margin: 0 0 10px;
    font-size: 15px;
    color: var(--cyan);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .surtitre {
    margin: 0 0 4px;
    color: var(--cyan);
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.1em;
  }

  .consigne {
    margin: 0;
    color: var(--orange);
    font-weight: 700;
  }

  .frise {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .frise li {
    padding: 8px 12px;
    border-top: 3px solid var(--ligne);
    color: var(--texte-2);
    font-size: 13px;
  }

  .frise li.fait {
    border-top-color: var(--bleu);
  }

  .frise li.courant {
    border-top-color: var(--cyan);
    color: var(--texte);
    font-weight: 700;
  }

  .colonnes {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    align-items: start;
    gap: 18px;
  }

  @media (max-width: 1100px) {
    .colonnes {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .carte {
    padding: 20px 22px;
    background: var(--panneau);
    border: 1px solid var(--ligne);
  }

  .grand {
    margin: 0 0 8px;
    font-size: 20px;
    font-weight: 700;
  }

  .detail {
    margin: 0;
    color: var(--texte-2);
    white-space: pre-line;
  }

  .chrono {
    margin: 18px 0 6px;
    font: 700 52px var(--police-code);
  }

  .chrono small {
    margin-left: 10px;
    color: var(--texte-2);
    font-size: 14px;
    font-weight: 400;
  }

  progress {
    width: 100%;
    accent-color: var(--cyan);
  }

  .jauges {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
    gap: 10px;
    margin: 16px 0 0;
  }

  .jauges div {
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
    font: 700 22px var(--police-code);
  }

  dd small {
    margin-left: 4px;
    font-size: 12px;
    font-weight: 400;
  }

  dd.note {
    color: var(--texte-2);
    font: 400 11px var(--police-code);
  }

  .alerte {
    margin-top: 14px;
    padding: 12px 14px;
    border: 1px solid var(--orange);
  }

  .ligne {
    display: block;
  }

  .refus {
    margin: 0;
    color: var(--rouge);
  }

  .defile {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--ligne);
    text-align: left;
    vertical-align: top;
  }

  th {
    color: var(--texte-2);
    font-weight: 400;
  }

  .chiffre {
    font: 400 12px var(--police-code);
  }

  .court {
    white-space: nowrap;
  }

  .verdict {
    padding: 2px 8px;
    border: 1px solid var(--texte-2);
    white-space: nowrap;
  }

  .verdict.bon {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  .verdict.refus {
    border-color: var(--orange);
    color: var(--orange);
  }

  .verdict.reference {
    border-color: var(--bleu);
    color: var(--bleu);
  }

  ol {
    padding-left: 18px;
  }

  ol.frise {
    padding: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 16px;
  }
</style>
