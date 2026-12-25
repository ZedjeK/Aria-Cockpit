<!--
  L'assistant : Équilibre, Économie et Performance. La page montre l'écran que Rust lui donne et renvoie le bouton
  choisi ; elle ne décide de rien.
-->
<script lang="ts">
  import { Bouton, Dialogue, Panneau, messageErreur } from 'aria-interface';
  import {
    arreterLaMesure,
    commencerLAssistant,
    etatDeLAssistant,
    repondreALAssistant,
    type Choix,
    type Ecran,
    type Ligne,
    type Objectif,
    type VueAssistant,
  } from '../api';
  import Bulle, { type Case, type Ton } from '../composants/Bulle.svelte';
  import EssaiBanc from '../composants/EssaiBanc.svelte';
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

  const dernier = (lignes: Ligne[], ton: Ligne['ton']) => [...lignes].reverse().find((l) => l.ton === ton);
  const chiffres = (l: Ligne) => [l.mesure, l.watts].filter((v) => v !== '–').join(' · ') || '–';

  /** Les cases de l'étape en cours : le réglage essayé, et à quoi le comparer. */
  function reperes(ecran: Ecran): Case[] {
    const cases: Case[] = [{ libelle: 'Réglage en place', valeur: ecran.reglage, large: true }];
    const valide = dernier(ecran.resultats, 'bon');
    if (valide) {
      cases.push({ libelle: 'Dernier validé', valeur: valide.reglage });
      cases.push({ libelle: 'Son résultat', valeur: chiffres(valide) });
    }
    const depart = ecran.resultats.find((l) => l.ton === 'reference');
    if (depart) cases.push({ libelle: 'Au départ', valeur: chiffres(depart), large: true });
    return cases;
  }

  const releves = $derived<Case[]>([
    { libelle: 'Température', valeur: arrondi(vue?.direct?.temperature), unite: '°C' },
    { libelle: 'Consommation', valeur: arrondi(vue?.direct?.watts), unite: 'W' },
    { libelle: 'Fréquence', valeur: arrondi(vue?.direct?.frequence), unite: 'MHz' },
    { libelle: 'Charge', valeur: arrondi(vue?.direct?.charge), unite: '%' },
  ]);

  /** Le genre de la bulle hors mesure ; « validé » seulement si la validation a tenu. */
  function genreDe(ecran: Ecran): { ton: Ton; genre: string } {
    if (ecran.vue === 'question') return { ton: 'question', genre: 'Ta décision' };
    if (ecran.vue === 'verdict') return { ton: 'cours', genre: 'Verdict' };
    if (ecran.vue === 'controle') return { ton: 'info', genre: 'Contrôle' };
    const valide = ecran.resultats.some((l) => l.ton === 'bon' && l.etape.startsWith('Validation'));
    return valide ? { ton: 'succes', genre: 'Validé' } : { ton: 'info', genre: 'Bilan' };
  }

  const AVANT: Case[] = [
    { libelle: 'NVIDIA App', valeur: 'Overclock vérifié automatiquement' },
    { libelle: 'Mémoire vidéo', valeur: 'Doit être libre' },
    { libelle: 'Banc d’essai', valeur: 'Plein écran à chaque mesure' },
    { libelle: 'Pendant ce temps', valeur: 'Ni jeu ni IA locale' },
  ];

  const restant = $derived.by(() => {
    if (!vue || vue.faites === null || vue.prevues === null) return '';
    const secondes = Math.max(0, vue.prevues - vue.faites);
    return `${Math.floor(secondes / 60)}:${String(secondes % 60).padStart(2, '0')}`;
  });
</script>

<svelte:window onkeydown={auClavier} />

{#if erreur && !vue?.enCours}
  <div role="alert"><Bulle ton="erreur" genre="Erreur" titre={erreur} /></div>
{/if}

{#if vue === null}
  <p class="discret">Lecture de la carte…</p>
{:else if vue.enCours}
  <div class="essai">
    {#if vue.ecran === null}
      <p class="grand">Préparation…</p>
    {:else}
      {@const ecran = vue.ecran}
      {@const mesurant = ecran.vue === 'mesure'}
      <header>
        <div>
          <p class="surtitre">Assistant {ecran.mode}</p>
          <h2>{ecran.titre}</h2>
        </div>
        {#if mesurant}
          <p class="consigne">Ne touche à rien : le PC ne fait que ça.</p>
        {/if}
      </header>

      <ol class="frise" aria-label="Parcours">
        {#each PARCOURS as [id, nom], i (id)}
          <li class:fait={i < rang} class:courant={i === rang} aria-current={i === rang ? 'step' : undefined}>{nom}</li>
        {/each}
      </ol>

      {#if erreur}<p class="refus" role="alert">{erreur}</p>{/if}

      <div class="plan" class:pose={!mesurant}>
        <div class="zone etape">
          {#if mesurant}
            <Bulle ton="cours" genre="En cours" titre={ecran.texte} annonce cases={reperes(ecran)}>
              <p class="phrase">{ecran.phrase || ecran.detail}</p>
              {#each ecran.notes as note (note)}<p class="reserve">{note}</p>{/each}
            </Bulle>
            {@const ecarte = dernier(ecran.resultats, 'refus')}
            {#if ecarte}
              <Bulle
                ton="alerte"
                genre="Écarté"
                code={ecarte.etape}
                titre={ecarte.verdict === 'refusé' ? 'Réglage refusé' : 'Pas plus rapide'}
                cases={[
                  { libelle: 'Réglage', valeur: ecarte.reglage, large: true },
                  { libelle: 'Cause', valeur: ecarte.cause, large: true },
                ]}
              />
            {/if}
          {:else}
            {@const genre = genreDe(ecran)}
            <Bulle
              ton={genre.ton}
              genre={genre.genre}
              titre={ecran.texte}
              annonce
              cases={ecran.tuiles.map((t) => ({ libelle: t.titre, valeur: t.valeur, unite: t.unite, note: t.note }))}
            >
              {#if ecran.detail}<p class="phrase">{ecran.detail}</p>{/if}
              <div class="actions">{@render choix(ecran)}</div>
            </Bulle>
          {/if}

          {#each ecran.alertes as a (a.titre)}
            <Bulle
              ton="erreur"
              genre="Alerte"
              titre={a.titre}
              cases={[
                ...(a.detail ? [{ libelle: 'Détail', valeur: a.detail, large: true }] : []),
                { libelle: 'Suite', valeur: a.conseil, large: true },
              ]}
            />
          {/each}

          {#if ecran.avis}
            <Bulle ton="info" genre="L’avis d’Aria" titre={ecran.avis.titre}>
              {#each ecran.avis.details as ligne, i (i)}<p class="phrase">{ligne}</p>{/each}
            </Bulle>
          {/if}
        </div>

        {#if mesurant}
          <div class="zone mesure">
            <Bulle ton="mesure" genre="Mesure" code="En direct">
              {#if vue.faites !== null && vue.prevues !== null}
                <p class="chrono">{restant}<small>restantes</small></p>
                <progress max={vue.prevues} value={vue.faites} aria-label="Avancement de la mesure"></progress>
              {/if}
              <dl class="releves">
                {#each releves as r (r.libelle)}
                  <div>
                    <dt>{r.libelle}</dt>
                    <dd>{r.valeur}<small>{r.unite}</small></dd>
                  </div>
                {/each}
              </dl>
              <div class="actions">
                <Bouton genre="discret" onclick={() => void arreterLaMesure().then(lire)}>Arrêter la mesure</Bouton>
                {@render choix(ecran)}
              </div>
            </Bulle>
          </div>
        {/if}

        <div class="zone resultats">
          <Bulle ton="liste" genre="Résultats" code={`${ecran.resultats.length} ligne${ecran.resultats.length > 1 ? 's' : ''}`}>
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
          </Bulle>
        </div>
      </div>
    {/if}
  </div>
{:else if vue.indisponible !== null}
  <Bulle ton="alerte" genre="Indisponible" titre={vue.indisponible} />
  {#if vue.bancPossible}<EssaiBanc surBatterie={vue.surBatterie} />{/if}
{:else}
  <Bulle ton="info" genre="Avant de commencer" cases={AVANT} />
  {#if vue.surBatterie}
    <Bulle ton="alerte" genre="Sur batterie" titre="Branche le PC">
      <p class="phrase">La carte est bridée sur batterie : les mesures seraient faussées.</p>
    </Bulle>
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
  {#if vue.bancPossible}<EssaiBanc surBatterie={vue.surBatterie} />{/if}
{/if}

{#snippet choix(ecran: Ecran)}
  {#each ecran.boutons as b (b.choix)}
    <Bouton
      genre={b.principal && ecran.vue !== 'mesure' ? 'principal' : 'discret'}
      desactive={envoi}
      onclick={() => (b.choix === 'garderAuDemarrage' ? (aGarder = true) : void repondre(b.choix))}
    >
      {b.libelle}
    </Bouton>
  {/each}
{/snippet}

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
    font-size: 24px;
    line-height: 1.15;
  }

  .surtitre {
    margin: 0 0 2px;
    color: var(--cyan);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  .consigne {
    margin: 0;
    color: var(--orange);
    font-weight: 700;
  }

  .frise {
    display: grid;
    flex: none;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .frise li {
    padding: 7px 10px;
    border-top: 3px solid var(--ligne);
    color: var(--texte-2);
    font-size: 12px;
  }

  .frise li.fait {
    border-top-color: var(--bleu);
  }

  .frise li.courant {
    border-top-color: var(--cyan);
    color: var(--texte);
    font-weight: 700;
  }

  .plan {
    display: grid;
    flex: none;
    grid-template-areas:
      'etape mesure'
      'resultats resultats';
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: 12px;
  }

  .plan.pose {
    grid-template-areas: 'etape resultats';
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
  }

  .zone {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .etape {
    grid-area: etape;
  }

  .mesure {
    grid-area: mesure;
  }

  .resultats {
    grid-area: resultats;
  }

  @media (max-width: 999px) {
    .plan,
    .plan.pose {
      grid-template-areas:
        'mesure'
        'etape'
        'resultats';
      grid-template-columns: minmax(0, 1fr);
    }

    .plan.pose {
      grid-template-areas:
        'etape'
        'resultats';
    }
  }

  .grand {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
  }

  .phrase {
    margin: 0;
    color: var(--texte-2);
    white-space: pre-line;
  }

  .reserve {
    margin: 0;
    color: var(--orange);
    font-size: 12px;
  }

  .chrono {
    margin: 0;
    font: 600 48px / 1 var(--police-code);
  }

  .chrono small {
    margin-left: 10px;
    color: var(--texte-2);
    font-size: 13px;
    font-weight: 400;
  }

  progress {
    width: 100%;
    height: 6px;
    border: 0;
    appearance: none;
  }

  progress::-webkit-progress-bar {
    background: var(--ligne);
  }

  progress::-webkit-progress-value {
    background: var(--cyan);
  }

  .releves {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    margin: 0;
  }

  .releves div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 12px;
    background: var(--fond);
  }

  .releves dt {
    color: var(--texte-2);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .releves dd {
    margin: 0;
    font: 600 22px var(--police-code);
  }

  .releves small {
    margin-left: 4px;
    font-size: 12px;
    font-weight: 400;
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
    font-size: 12px;
  }

  th,
  td {
    padding: 5px 8px;
    border-bottom: 1px solid var(--ligne);
    text-align: left;
    vertical-align: top;
  }

  th {
    color: var(--texte-2);
    font-weight: 500;
  }

  .chiffre {
    font-family: var(--police-code);
  }

  .court {
    white-space: nowrap;
  }

  .verdict {
    display: inline-block;
    padding: 1px 8px;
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

  /* Plein écran sur un grand moniteur : trois colonnes, lisibles depuis le fauteuil. */
  @media (min-width: 1800px) {
    .essai {
      justify-content: safe center;
      gap: 36px;
      padding: 48px 64px;
    }

    h2 {
      font-size: 48px;
    }

    .frise li {
      font-size: 16px;
    }

    .plan {
      grid-template-areas: 'etape mesure resultats';
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.25fr);
      gap: 24px;
    }

    .plan.pose {
      grid-template-areas: 'etape resultats';
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr);
    }

    .zone {
      gap: 24px;
    }

    .phrase {
      font-size: 15px;
    }

    .chrono {
      font-size: 140px;
    }

    .releves dd {
      font-size: 56px;
    }

    table {
      font-size: 16px;
    }

    th,
    td {
      padding: 14px 8px;
    }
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
    margin-top: 6px;
  }
</style>
