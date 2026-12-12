<!--
  La ventilation : une courbe toute faite ou la tienne, que l'appli tient tant qu'elle tourne. `partie` choisit ce que
  la page montre : la courbe elle-même (onglet Ventilateur) ou les courbes gardées (onglet Mes profils). Rien n'est
  envoyé aux ventilateurs sans confirmation, et rendre la main au pilote se fait toujours d'un clic.
-->
<script lang="ts">
  import { ASavoir, Bouton, CarteChoix, Dialogue, Panneau, messageErreur } from 'aria-interface';
  import {
    appliquerLaCourbe,
    directDeLaVentilation,
    enregistrerUneCourbe,
    etatDeLaVentilation,
    rendreLaMainAuPilote,
    supprimerUneCourbe,
    type CourbeVue,
    type DirectVentilation,
    type PointCourbe,
    type VueVentilation,
  } from '../api';
  import { PLEIN_REGIME, POINTS_MAX, POINTS_MIN, TEMPERATURE_MAX, TEMPERATURE_MIN, memesPoints, resume, verifierCourbe } from '../courbe';

  interface Props {
    partie: 'page' | 'courbes';
  }
  let { partie }: Props = $props();

  /** Entre deux lectures de ce que la courbe fait, en millisecondes. */
  const RELECTURE = 1000;
  const PERSO = 'perso';

  let vue = $state<VueVentilation | null>(null);
  let direct = $state<DirectVentilation | null>(null);
  let erreur = $state('');
  let enCours = $state(false);
  let retour = $state<{ texte: string; erreur: boolean } | null>(null);

  let choix = $state<string>(PERSO);
  let perso = $state<PointCourbe[]>([
    { temperature: 45, vitesse: 35 },
    { temperature: 60, vitesse: 50 },
    { temperature: 70, vitesse: 65 },
    { temperature: 80, vitesse: 85 },
  ]);
  /** Le nom d'une courbe gardée chargée dans « Ma courbe » ; vide dès qu'un point change. */
  let nomCharge = $state('');
  let garder = $state(false);
  let nomProfil = $state('');
  let aAppliquer = $state<{ nom: string; points: PointCourbe[] } | null>(null);
  let aSupprimer = $state<string | null>(null);

  const faites = $derived(vue?.toutesFaites ?? []);
  const points = $derived<PointCourbe[]>(choix === PERSO ? perso : (faites.find((c) => c.nom === choix)?.points ?? perso));
  const probleme = $derived(verifierCourbe(points));
  const enPlace = $derived(direct?.enPlace ?? null);
  const nomChoisi = $derived(choix === PERSO ? nomCharge || 'Ma courbe' : choix);

  /** Ce que la carte accepte : en dessous du minimum, seul le pilote arrête les ventilateurs. */
  const plage = (v: number) => Math.min(Math.max(v, vue?.min ?? 0), vue?.max ?? 100);

  // Le dessin : 20 à 95 °C en abscisse, 0 à 100 % en ordonnée.
  const x = (t: number) => 30 + ((t - TEMPERATURE_MIN) / (TEMPERATURE_MAX - TEMPERATURE_MIN)) * 520;
  const y = (p: number) => 170 - (p / 100) * 150;
  const trace = $derived(points.map((p) => `${x(p.temperature)},${y(p.vitesse)}`).join(' '));
  const vivant = $derived(
    direct?.releve?.temperature != null ? { t: direct.releve.temperature, v: direct.releve.imposee } : null,
  );

  function placer(v: VueVentilation) {
    const d = v.derniere;
    if (d !== null && !v.toutesFaites.some((c) => c.nom === d.nom)) {
      perso = d.points.map((p) => ({ ...p }));
      nomCharge = d.nom === 'Personnalisée' ? '' : d.nom;
    }
    const tenue = v.direct.enPlace;
    if (tenue !== null) {
      choix = v.toutesFaites.some((c) => c.nom === tenue.nom) ? tenue.nom : PERSO;
      garder = tenue.garder;
    } else {
      choix = d !== null && v.toutesFaites.some((c) => c.nom === d.nom) ? d.nom : PERSO;
      garder = d?.garder ?? false;
    }
  }

  async function lire(premiere = false) {
    try {
      const lue = await etatDeLaVentilation();
      vue = lue;
      direct = lue.direct;
      erreur = '';
      if (premiere) placer(lue);
      if (lue.note !== null) retour = { texte: lue.note, erreur: false };
    } catch (e) {
      erreur = messageErreur(e);
    }
  }

  async function suivre() {
    try {
      direct = await directDeLaVentilation();
    } catch {
      // La prochaine lecture dira ce qui se passe.
    }
  }

  $effect(() => {
    void lire(true);
    const minuterie = setInterval(() => {
      // Fenêtre cachée : rien à montrer, donc rien à relire.
      if (!document.hidden) void suivre();
    }, RELECTURE);
    return () => clearInterval(minuterie);
  });

  async function agir(action: () => Promise<void>, fait: string) {
    aAppliquer = null;
    aSupprimer = null;
    retour = null;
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
    retour = { texte: refus || fait, erreur: refus !== '' };
  }

  function ajouterUnPoint() {
    const dernier = perso[perso.length - 1];
    if (!dernier || perso.length >= POINTS_MAX) return;
    if (dernier.temperature >= TEMPERATURE_MAX) {
      retour = { texte: `Le dernier point est déjà à ${TEMPERATURE_MAX} °C : baisse-le pour en ajouter un.`, erreur: true };
      return;
    }
    retour = null;
    perso.push({
      temperature: Math.min(TEMPERATURE_MAX, dernier.temperature + 5),
      vitesse: Math.min(100, dernier.vitesse + 5),
    });
    nomCharge = '';
  }

  function retirerUnPoint() {
    if (perso.length > POINTS_MIN) perso.pop();
    nomCharge = '';
  }

  function partirDeCetteCourbe() {
    perso = points.map((p) => ({ ...p }));
    nomCharge = '';
    choix = PERSO;
  }

  function appliquer(nom: string, courbe: PointCourbe[]) {
    aAppliquer = { nom, points: courbe.map((p) => ({ ...p })) };
  }

  /** Une courbe gardée, mise dans « Ma courbe » pour être vue ou retouchée. */
  const estEnPlace = (c: CourbeVue) =>
    enPlace !== null && enPlace.nom === c.nom && memesPoints(enPlace.points, c.points);
</script>

{#if erreur}
  <ASavoir titre="Indisponible">{erreur}</ASavoir>
{:else if vue === null}
  <p class="discret">Lecture des ventilateurs…</p>
{:else if vue.indisponible !== null}
  <ASavoir titre="Ventilateurs non pilotables">{vue.indisponible}</ASavoir>
{:else}
  {#if direct?.echec}
    <ASavoir titre="Courbe arrêtée">
      {direct.echec} Les ventilateurs sont rendus au pilote NVIDIA.
    </ASavoir>
  {/if}
  {#if vue.autreOutil}
    <ASavoir titre="Ventilateurs déjà en manuel">
      Un autre outil (MSI Afterburner, le logiciel du fabricant…) les pilote peut-être, ou Aria Cockpit s'est arrêté sans les
      rendre. Ferme l'autre outil avant d'appliquer une courbe, sinon les deux se contrediront ; « Rendre la main au pilote »
      les remet en automatique.
      <div class="actions">
        <Bouton petit desactive={enCours} onclick={() => void agir(rendreLaMainAuPilote, 'Ventilateurs rendus au pilote NVIDIA.')}>
          Rendre la main au pilote
        </Bouton>
      </div>
    </ASavoir>
  {/if}

  {#if partie === 'page'}
    <p role="status" class="etat" class:tenue={enPlace !== null}>
      {#if enPlace}
        Courbe « {enPlace.nom} » en place{#if vivant} · {vivant.t} °C · ventilateurs {vivant.v === null ? 'au pilote (sous le premier point)' : `${vivant.v} %`}{/if}
      {:else}
        Pilote NVIDIA (automatique)
      {/if}
    </p>
    <p class="discret">
      {vue.ventilateurs} ventilateur{vue.ventilateurs > 1 ? 's' : ''} · vitesse imposée de {vue.min} à {vue.max} % (en dessous, seul
      le pilote peut les arrêter).
    </p>

    <div class="cartes">
      {#each faites as c (c.nom)}
        <CarteChoix groupe="courbe" valeur={c.nom} titre={c.nom} bind:choisie={choix}>{resume(c.points)}</CarteChoix>
      {/each}
      <CarteChoix groupe="courbe" valeur={PERSO} titre="Ma courbe" bind:choisie={choix}>Tu places les points toi-même.</CarteChoix>
    </div>

    <Panneau titre={choix === PERSO ? (nomCharge ? `Ma courbe · ${nomCharge}` : 'Ma courbe') : `Courbe ${choix}`} accentue>
      <svg class="courbe" viewBox="0 0 580 190" role="img" aria-label="Courbe de ventilation : température en abscisse, vitesse en ordonnée">
        {#each [0, 25, 50, 75, 100] as p (p)}
          <line class="grille" x1="30" x2="550" y1={y(p)} y2={y(p)} />
        {/each}
        {#if points.length >= 2 && probleme === ''}
          <polyline class="trace" points={trace} />
        {/if}
        {#each points as p, i (i)}
          <circle class="point" cx={x(p.temperature)} cy={y(p.vitesse)} r="5" />
        {/each}
        {#if vivant && vivant.v !== null}
          <circle class="direct" cx={x(vivant.t)} cy={y(vivant.v)} r="6" />
        {/if}
        {#each [20, 35, 50, 65, 80, 95] as t (t)}
          <text class="axe" x={x(t) - 8} y="186">{t}°</text>
        {/each}
        {#each [0, 50, 100] as p (p)}
          <text class="axe" x="4" y={y(p) + 3}>{p}%</text>
        {/each}
      </svg>

      <table>
        <thead><tr><th>Point</th><th>Température (°C)</th><th>Vitesse (%)</th></tr></thead>
        <tbody>
          {#if choix === PERSO}
            {#each perso as p, i (i)}
              <tr>
                <td class="code">{i + 1}</td>
                <td>
                  <input type="number" min={TEMPERATURE_MIN} max={TEMPERATURE_MAX} bind:value={p.temperature} oninput={() => (nomCharge = '')} aria-label={`Température du point ${i + 1}`} />
                </td>
                <td>
                  <input type="number" min="0" max="100" bind:value={p.vitesse} oninput={() => (nomCharge = '')} aria-label={`Vitesse du point ${i + 1}`} />
                </td>
              </tr>
            {/each}
          {:else}
            {#each points as p, i (i)}
              <tr>
                <td class="code">{i + 1}</td>
                <td class="code">{p.temperature} °C</td>
                <td class="code">{p.vitesse} %</td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>

      {#if choix === PERSO}
        <div class="rangee">
          <Bouton petit genre="discret" desactive={perso.length >= POINTS_MAX} onclick={ajouterUnPoint}>Ajouter un point</Bouton>
          <Bouton petit genre="discret" desactive={perso.length <= POINTS_MIN} onclick={retirerUnPoint}>Retirer un point</Bouton>
          <span class="discret">De {POINTS_MIN} à {POINTS_MAX} points, de {TEMPERATURE_MIN} à {TEMPERATURE_MAX} °C. La vitesse ne peut pas baisser quand la température monte.</span>
        </div>
        {#if probleme}<p class="refus" role="alert">{probleme}</p>{/if}
      {:else}
        <div class="rangee">
          <Bouton petit genre="discret" onclick={partirDeCetteCourbe}>Partir de cette courbe pour la mienne</Bouton>
        </div>
      {/if}
      <p class="discret">
        Sous le premier point, le pilote reprend la main ; au-delà du dernier, la vitesse reste la sienne. À partir de {PLEIN_REGIME} °C,
        plein régime quelle que soit la courbe.
      </p>

      <label class="case">
        <input type="checkbox" bind:checked={garder} />
        <span>Relancer la courbe à chaque ouverture d’Aria Cockpit (pour qu’elle reparte avec Windows, active « Démarrer avec Windows » dans les Paramètres)</span>
      </label>

      <div class="actions">
        <Bouton genre="discret" desactive={enCours} onclick={() => void agir(rendreLaMainAuPilote, 'Ventilateurs rendus au pilote NVIDIA.')}>
          Revenir à la courbe d’usine
        </Bouton>
        <Bouton genre="principal" desactive={enCours || probleme !== ''} onclick={() => appliquer(nomChoisi, points)}>
          Appliquer la courbe
        </Bouton>
      </div>
    </Panneau>

    {#if choix === PERSO}
      <Panneau titre="Garder cette courbe">
        <div class="nommer">
          <label>
            <span>Nom, pour la retrouver dans Mes profils</span>
            <input type="text" bind:value={nomProfil} maxlength="60" />
          </label>
          <Bouton
            desactive={enCours || nomProfil.trim() === '' || probleme !== ''}
            onclick={() => void agir(async () => (await enregistrerUneCourbe(nomProfil, points), (nomProfil = ''), undefined), 'Courbe enregistrée dans Mes profils.')}
          >
            Enregistrer
          </Bouton>
        </div>
      </Panneau>
    {/if}
  {:else}
    <Panneau titre="Courbes de ventilation">
      <ul>
        {#each faites as c (c.nom)}
          <li>
            <span class="nom"><strong>{c.nom}</strong> <small class="marque">toute faite</small><small>{resume(c.points)}</small></span>
            {#if estEnPlace(c)}<span class="marque cyan">en place</span>{/if}
            <Bouton petit desactive={enCours || estEnPlace(c)} onclick={() => appliquer(c.nom, c.points)}>Appliquer</Bouton>
          </li>
        {/each}
        {#each vue.mesCourbes as c (c.nom)}
          <li>
            <span class="nom"><strong>{c.nom}</strong> <small class="marque">à toi</small><small>{resume(c.points)}</small></span>
            {#if estEnPlace(c)}<span class="marque cyan">en place</span>{/if}
            <Bouton petit desactive={enCours || estEnPlace(c)} onclick={() => appliquer(c.nom, c.points)}>Appliquer</Bouton>
            <Bouton petit genre="discret" desactive={enCours} onclick={() => (aSupprimer = c.nom)}>Supprimer</Bouton>
          </li>
        {/each}
      </ul>
      <p class="discret">Ta courbe se dessine et s’enregistre dans l’onglet Ventilateur. Appliquer une courbe ne change pas le profil GPU.</p>
    </Panneau>
  {/if}

  {#if retour}
    <p class="retour" class:erreur={retour.erreur} role="status">{retour.texte}</p>
  {/if}
{/if}

{#if aAppliquer !== null && vue}
  <Dialogue titre={`Courbe de ventilation « ${aAppliquer.nom} »`} fermer={() => (aAppliquer = null)}>
    <ul>
      <li>
        <span class="nom">Sous {aAppliquer.points[0]?.temperature ?? TEMPERATURE_MIN} °C</span>
        <span class="valeurs">Pilote NVIDIA (arrêt au repos conservé)</span>
      </li>
      {#each aAppliquer.points as p, i (i)}
        <li>
          <span class="nom">{p.temperature} °C</span>
          <span class="valeurs"><strong>{plage(p.vitesse)} %</strong></span>
        </li>
      {/each}
      <li>
        <span class="nom">{PLEIN_REGIME} °C et plus</span>
        <span class="valeurs"><strong>{vue.max} %</strong>, quelle que soit la courbe</span>
      </li>
    </ul>
    <p>
      La courbe est tenue tant qu’Aria Cockpit tourne. S’il se ferme, même brutalement, le pilote NVIDIA reprend la main. Le
      pilote bride aussi la carte si elle chauffe trop.
    </p>
    {#if vue.autreOutil}
      <p>Les ventilateurs sont déjà en manuel : ferme l’autre outil qui les pilote, sinon les deux se contrediront.</p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aAppliquer = null)}>Annuler</Bouton>
      <Bouton
        genre="principal"
        onclick={() => {
          const a = aAppliquer;
          if (a === null) return;
          void agir(() => appliquerLaCourbe(a.nom, a.points, garder), `Courbe « ${a.nom} » en place.`);
        }}
      >
        Appliquer
      </Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if aSupprimer !== null}
  <Dialogue titre="Supprimer la courbe ?" fermer={() => (aSupprimer = null)}>
    <p>« {aSupprimer} » est supprimée pour de bon. La courbe en place ne change pas.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (aSupprimer = null)}>Annuler</Bouton>
      <Bouton
        genre="principal"
        onclick={() => {
          const nom = aSupprimer ?? '';
          void agir(() => supprimerUneCourbe(nom), 'Courbe supprimée.');
        }}
      >
        Supprimer
      </Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  .etat {
    margin: 0 0 4px;
    font: 700 14px var(--police);
    color: var(--texte-2);
  }

  .etat.tenue {
    color: var(--cyan);
  }

  .cartes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 12px;
    margin: 12px 0;
  }

  .courbe {
    width: 100%;
    max-height: 260px;
  }

  .grille {
    stroke: var(--ligne);
  }

  .trace {
    fill: none;
    stroke: var(--cyan);
    stroke-width: 2.5;
  }

  .point {
    fill: var(--orange);
  }

  .direct {
    fill: none;
    stroke: var(--texte);
    stroke-width: 2;
  }

  .axe {
    fill: var(--texte-2);
    font: 400 10px var(--police-code);
  }

  table {
    width: 100%;
    margin-top: 10px;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 5px 8px;
    text-align: left;
    border-bottom: 1px solid var(--ligne);
  }

  th {
    color: var(--texte-2);
    font-weight: 700;
  }

  .code {
    font: 400 12px var(--police-code);
  }

  td input {
    width: 100px;
  }

  .rangee {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-top: 8px;
  }

  .refus {
    margin: 8px 0 0;
    color: var(--rouge);
  }

  label {
    display: grid;
    grid-template-columns: 1fr;
    gap: 4px;
    margin-top: 12px;
  }

  label.case {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .nommer {
    display: flex;
    align-items: flex-end;
    gap: 14px;
  }

  .nommer label {
    flex: 1;
    margin-top: 0;
  }

  .nommer input {
    width: 100%;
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

  small.marque {
    display: inline;
    margin-left: 6px;
  }

  .marque {
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--texte-2);
  }

  .marque.cyan {
    color: var(--cyan);
  }

  .valeurs {
    font: 400 12px var(--police-code);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 12px;
  }

  .retour {
    position: sticky;
    bottom: 0;
    margin: 12px 0 0;
    padding: 10px 14px;
    background: var(--fond);
    border: 1px solid var(--ligne);
  }

  .retour.erreur {
    color: var(--rouge);
  }
</style>
