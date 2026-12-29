<!--
  L'espace disque : les disques du PC, et ce qui prend la place, dossier par dossier. L'analyse vit dans
  espace.svelte.ts : elle continue quand on change de page. Ce qui est coché part à la corbeille, après un aperçu et
  l'accord de la personne. La page ne donne à Rust que des numéros de dossiers et des noms de fichiers, jamais un chemin.
-->
<script lang="ts">
  import {
    ASavoir,
    Bouton,
    Jauge,
    Panneau,
    SousOnglets,
    TacheEnCours,
    messageErreur,
    octetsLisibles,
    taches,
    type Outils,
  } from 'aria-interface';
  import { montrerDansLExplorateur, type BlocEspace, type LigneEspace, type TriEspace } from '../api';
  import AnneauEspace from '../composants/AnneauEspace.svelte';
  import ApercuDuMenage from '../composants/ApercuDuMenage.svelte';
  import BarreDuMenage from '../composants/BarreDuMenage.svelte';
  import BilanDuMenage from '../composants/BilanDuMenage.svelte';
  import CarteEspace from '../composants/CarteEspace.svelte';
  import DoublonsEspace from '../composants/DoublonsEspace.svelte';
  import FiltresEspace from '../composants/FiltresEspace.svelte';
  import ListeTrouvailles from '../composants/ListeTrouvailles.svelte';
  import RechercheEspace from '../composants/RechercheEspace.svelte';
  import TypesAges from '../composants/TypesAges.svelte';
  import {
    TACHE_ANALYSE,
    TACHE_DOUBLONS,
    TACHE_MENAGE,
    TACHE_RECHERCHE,
    TACHE_TYPES,
    cheminLisible,
    choixDe,
    cocheDeLaRangee,
    estCePc,
    memeChoix,
    pourcentage,
    resumeDesFiltres,
    tacheEnCours,
  } from '../espace';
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

  const ONGLETS = [
    { id: 'explorer', titre: 'Explorer' },
    { id: 'gros', titre: 'Plus gros fichiers' },
    { id: 'types', titre: 'Types et âge' },
    { id: 'recherche', titre: 'Recherche' },
    { id: 'doublons', titre: 'Doublons' },
  ];
  let onglet = $state('explorer');
  let vue = $state<'carte' | 'anneau'>('carte');
  let survol = $state.raw<BlocEspace | null>(null);
  let portee = $state<'tout' | 'choix'>('tout');
  let cadreDuTableau = $state<HTMLDivElement>();

  const mesure = $derived(espace.mesure);
  const racine = $derived(espace.bilan?.racine ?? null);
  const tache = $derived(tacheEnCours(taches, TACHE_ANALYSE));
  const tacheDesTypes = $derived(tacheEnCours(taches, TACHE_TYPES));
  const tacheDeRecherche = $derived(tacheEnCours(taches, TACHE_RECHERCHE));
  const tacheDesDoublons = $derived(tacheEnCours(taches, TACHE_DOUBLONS));
  const tacheDuMenage = $derived(tacheEnCours(taches, TACHE_MENAGE));
  /** Rust ne touche au disque que pour une demande à la fois. */
  const occupe = $derived(
    espace.enCours ||
      espace.rechercheEnCours ||
      espace.doublonsEnCours ||
      espace.menageEnCours ||
      tacheDesTypes !== undefined,
  );
  /** La ligne de l'élément choisi : ouvrir le tableau jusqu'à lui l'a lue. */
  const cocheDuChoix = $derived.by(() => {
    const rangee = espace.rangees.find((r) => memeChoix(espace.choix, choixDe(r.ligne)));
    return rangee ? cocheDeLaRangee(rangee) : null;
  });
  const filtres = $derived(espace.bilan ? resumeDesFiltres(espace.bilan.filtres) : []);
  /** Le dossier choisi, ou celui des fichiers choisis ; la racine, c'est toute l'analyse. */
  const dossierChoisi = $derived(espace.choix && espace.choix.id !== 0 ? espace.filDuChoix.at(-1) : undefined);
  const surLeChoix = $derived(portee === 'choix' && dossierChoisi !== undefined);
  const dossierDesTypes = $derived(surLeChoix ? (dossierChoisi?.id ?? 0) : 0);

  // Ces onglets ne se lisent qu'une fois ouverts.
  $effect(() => {
    if (!espace.bilan || espace.enCours) return;
    if (onglet === 'gros') void espace.lireLesGros();
    if (onglet === 'types') void espace.repartir(dossierDesTypes, mesure);
    if (onglet === 'recherche') void espace.lireLesFamilles();
  });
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

  function nomDuBloc(bloc: BlocEspace): string {
    if (bloc.genre === 'fichiers') return bloc.fichiers > 1 ? `${nombre.format(bloc.fichiers)} fichiers ici` : '1 fichier ici';
    if (bloc.genre === 'reste') return bloc.nombre > 1 ? `${nombre.format(bloc.nombre)} autres` : '1 autre';
    return bloc.nom;
  }

  const seMontre = (ligne: LigneEspace): boolean =>
    ligne.genre === 'fichier' || (ligne.genre === 'dossier' && !estCePc(ligne));

  function ouvrirLaLigne(ligne: LigneEspace) {
    void espace.choisir(choixDe(ligne));
    void espace.basculer(ligne);
  }

  function remonter() {
    const parent = espace.filDeLaCarte.at(-2);
    if (parent) void espace.voir(parent.id);
  }

  /** Fait défiler le tableau, et lui seul, jusqu'à la ligne choisie dans une autre vue. */
  function amener(ligne: HTMLElement) {
    const cadre = cadreDuTableau;
    if (!cadre) return;
    const [zone, place] = [cadre.getBoundingClientRect(), ligne.getBoundingClientRect()];
    const entete = cadre.querySelector('thead')?.getBoundingClientRect().height ?? 0;
    if (place.top < zone.top + entete || place.bottom > zone.bottom) {
      cadre.scrollTop += place.top - zone.top - (zone.height - place.height) / 2;
    }
  }

  async function montrer(dossier: number, fichier: string | null) {
    if (!espace.bilan) return;
    try {
      await montrerDansLExplorateur(espace.bilan.numero, dossier, fichier);
    } catch (e) {
      signaler(messageErreur(e), true);
    }
  }
</script>

<h1>Espace disque</h1>
<p class="sous-titre">Ce qui prend la place sur ton PC, dossier par dossier. Ce que tu coches part à la corbeille, seulement après ton accord.</p>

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
          <Bouton petit desactive={occupe} onclick={() => void espace.analyser({ genre: 'disque', chemin: d.chemin })}>
            Analyser {d.chemin}
          </Bouton>
        </li>
      {/each}
    </ul>
  {/if}
  <FiltresEspace bind:saisie={espace.filtres} desactive={occupe} />
  <div class="actions">
    <Bouton desactive={occupe} onclick={() => void espace.analyserUnDossier()}>Analyser un dossier…</Bouton>
    <Bouton
      genre="principal"
      desactive={occupe || !espace.disques?.length}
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
    {#if filtres.length > 0}
      <p class="attention">Filtré : {filtres.join(' · ')}. Le reste n’est pas compté.</p>
    {/if}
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

  </Panneau>
{:else if espace.oubliee}
  <p class="discret" role="status">
    La fenêtre est restée cachée un moment : l’analyse a été effacée pour rendre sa mémoire au PC. Relance-la quand tu veux.
  </p>
{:else if espace.disques !== null && !espace.erreur}
  <p class="discret">Choisis ce que tu veux analyser.</p>
{/if}

{#if tacheDuMenage}
  {#key tacheDuMenage.id}
    <TacheEnCours tache={tacheDuMenage} {signaler} />
  {/key}
{/if}

{#if racine && espace.bilan && !espace.enCours}
  <SousOnglets onglets={ONGLETS} bind:actif={onglet} />

  <!-- Toujours là : elle décalerait sinon la carte sous la souris au premier clic. -->
  <div class="choix">
    {#if espace.choix && espace.filDuChoix.length > 0}
      {@const choix = espace.choix}
      <p>
        <span class="discret">Choisi :</span>
        <span class="code">{cheminLisible(espace.filDuChoix, choix.nom)}</span>{choix.genre === 'fichiers' ? ' (ses fichiers)' : ''}
      </p>
      {#if cocheDuChoix}
        {@const coche = cocheDuChoix}
        {@const oui = espace.coches.has(coche.cle)}
        <Bouton petit desactive={occupe} onclick={() => espace.cocher([coche], !oui)}>
          {oui ? 'Décocher' : 'Cocher pour la corbeille'}
        </Bouton>
      {/if}
      {#if !estCePc({ id: choix.id, nom: racine.nom })}
        <Bouton petit onclick={() => void montrer(choix.id, choix.genre === 'fichier' ? choix.nom : null)}>
          Montrer dans l’Explorateur
        </Bouton>
      {/if}
    {:else}
      <p class="discret">Rien de choisi : clique sur un élément, il se montre dans toutes les vues.</p>
    {/if}
  </div>

  {#if onglet === 'explorer'}
    <Panneau titre="Explorer" titreCache>
      {#if espace.carte}
        <div class="tete">
          <nav aria-label="Dossier montré par la carte">
            {#each espace.filDeLaCarte as etape, i (etape.id)}
              {#if i > 0}<span class="discret" aria-hidden="true">›</span>{/if}
              <button
                type="button"
                class="etape"
                aria-current={i === espace.filDeLaCarte.length - 1 ? 'location' : undefined}
                onclick={() => void espace.voir(etape.id)}
              >
                {etape.nom}
              </button>
            {/each}
          </nav>
          <div class="vues" role="group" aria-label="Forme">
            <button type="button" aria-pressed={vue === 'carte'} onclick={() => (vue = 'carte')}>Carte</button>
            <button type="button" aria-pressed={vue === 'anneau'} onclick={() => (vue = 'anneau')}>Anneau</button>
          </div>
        </div>
        {#if espace.carte.enfants.length === 0}
          <p class="discret">Rien à dessiner : ce dossier ne pèse rien.</p>
        {:else if vue === 'carte'}
          <CarteEspace
            racine={espace.carte}
            choix={espace.choix}
            filDuChoix={espace.filDuChoix}
            nomDe={nomDuBloc}
            surChoix={(b) => void espace.choisir(choixDe(b))}
            surOuvrir={(id) => void espace.voir(id)}
            surRemonter={remonter}
            surSurvol={(b) => (survol = b)}
          />
          <p class="legende discret">
            {#if survol}
              <strong>{nomDuBloc(survol)}</strong> · {octetsLisibles(survol.poids)} · {pourcentage(survol.poids, espace.carte.poids)}
              de {espace.carte.nom}
            {:else}
              Un clic choisit, un second clic ouvre le dossier.
            {/if}
          </p>
        {:else}
          <AnneauEspace
            racine={espace.carte}
            choix={espace.choix}
            nomDe={nomDuBloc}
            surChoix={(b) => void espace.choisir(choixDe(b))}
            surOuvrir={(id) => void espace.voir(id)}
          />
        {/if}
      {/if}

    <div class="defile" bind:this={cadreDuTableau}>
      <table>
        <thead>
          <tr>
            <th scope="col" class="cocher"><span class="cache">Cocher</span></th>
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
            {@const choisie = memeChoix(espace.choix, choixDe(r.ligne))}
            {@const coche = cocheDeLaRangee(r)}
            <tr class:choisie aria-current={choisie ? 'true' : undefined} {@attach choisie ? amener : null}>
              <td class="cocher">
                {#if coche}
                  <input
                    type="checkbox"
                    aria-label={`Cocher ${r.ligne.nom}`}
                    checked={espace.coches.has(coche.cle)}
                    disabled={occupe}
                    onchange={(e) => {
                      espace.cocher([coche], e.currentTarget.checked);
                      // Une dernière copie se refuse : la case redit ce qui est vraiment coché.
                      e.currentTarget.checked = espace.coches.has(coche.cle);
                    }}
                  />
                {/if}
              </td>
              <td class="nom" style:--niveau={r.niveau}>
                <span class="part" aria-hidden="true"><i style:width={`${r.part * 100}%`}></i></span>
                {#if r.ligne.ouvrable}
                  <button
                    type="button"
                    class="ouvrir"
                    aria-expanded={r.ouverte}
                    title={r.ligne.nom}
                    onclick={() => ouvrirLaLigne(r.ligne)}
                  >
                    <span class="fleche" class:ouverte={r.ouverte} aria-hidden="true">▸</span>
                    <span class="texte" class:reuni={r.ligne.genre !== 'dossier'}>{nomDe(r.ligne)}</span>
                  </button>
                {:else if r.ligne.genre === 'reste'}
                  <span class="feuille"><span class="texte reuni">{nomDe(r.ligne)}</span></span>
                {:else}
                  <button type="button" class="feuille" title={r.ligne.nom} onclick={() => void espace.choisir(choixDe(r.ligne))}>
                    <span class="texte">{nomDe(r.ligne)}</span>
                  </button>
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
                    onclick={() => void montrer(r.ligne.id, r.ligne.genre === 'fichier' ? r.ligne.nom : null)}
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
  {:else if onglet === 'gros'}
    <Panneau titre="Plus gros fichiers" titreCache>
      {#if espace.gros?.length === 0}
        <p class="discret">Aucun fichier dans cette analyse.</p>
      {:else if espace.gros}
        <p class="discret">
          {espace.gros.length > 1 ? `Les ${nombre.format(espace.gros.length)} plus gros fichiers pèsent` : 'Le plus gros fichier pèse'}
          {octetsLisibles(espace.gros.reduce((total, g) => total + g.taille, 0))}.
        </p>
        <ListeTrouvailles
          trouvailles={espace.gros}
          choix={espace.choix}
          surChoix={(c) => void espace.choisir(c)}
          surMontrer={(g) => void montrer(g.dossier, g.nom)}
          coches={espace.coches}
          desactive={occupe}
          surCocher={(elements, oui) => espace.cocher(elements, oui)}
        />
      {:else}
        <p class="discret">Lecture…</p>
      {/if}
    </Panneau>
  {:else if onglet === 'recherche'}
    <Panneau titre="Recherche" titreCache>
      <RechercheEspace
        bind:saisie={espace.recherche}
        bind:dans={espace.chercherDans}
        {dossierChoisi}
        familles={espace.familles ?? []}
        desactive={occupe}
        surChercher={() => void espace.chercher()}
      />
    </Panneau>
    {#if tacheDeRecherche}
      {#key tacheDeRecherche.id}
        <TacheEnCours tache={tacheDeRecherche} {signaler} />
      {/key}
    {:else if espace.erreurRecherche}
      <ASavoir titre="Recherche impossible">{espace.erreurRecherche}</ASavoir>
    {:else if espace.recolte}
      {@const r = espace.recolte}
      <Panneau titre="Résultats" titreCache>
        <p class="discret" role="status">
          {#if r.nombre === 0}
            Rien ne répond à ces critères{r.dans ? ` dans ${r.dans.nom}` : ''}.
          {:else}
            {nombre.format(r.nombre)} trouvé{r.nombre > 1 ? 's' : ''}{r.dans ? ` dans ${r.dans.nom}` : ''}, {octetsLisibles(r.taille)}{r
              .trouves.length < r.nombre
              ? ` ; les ${nombre.format(r.trouves.length)} plus lourds sont montrés`
              : ''}.
          {/if}
        </p>
        {#if r.arretee}<p class="attention">Recherche arrêtée avant la fin : il peut en manquer.</p>{/if}
        {#if r.illisibles > 0}
          <p class="discret">
            {r.illisibles > 1 ? `${nombre.format(r.illisibles)} dossiers n’ont` : 'Un dossier n’a'} pas pu être relu{r.illisibles > 1
              ? 's'
              : ''}.
          </p>
        {/if}
        {#if r.trouves.length > 0}
          {#key r}
            <ListeTrouvailles
              trouvailles={r.trouves}
              choix={espace.choix}
              surChoix={(c) => void espace.choisir(c)}
              surMontrer={(t) => void montrer(t.dossier, t.genre === 'fichier' ? t.nom : null)}
              coches={espace.coches}
              desactive={occupe}
              surCocher={(elements, oui) => espace.cocher(elements, oui)}
            />
          {/key}
        {/if}
      </Panneau>
    {/if}
  {:else if onglet === 'doublons'}
    <DoublonsEspace {dossierChoisi} {mesure} desactive={occupe} surMontrer={(c) => void montrer(c.dossier, c.nom)} />
    {#if tacheDesDoublons}
      {#key tacheDesDoublons.id}
        <TacheEnCours tache={tacheDesDoublons} {signaler} />
      {/key}
    {/if}
  {:else}
    <div class="vues portee" role="group" aria-label="Ce qui est compté">
      <button type="button" aria-pressed={!surLeChoix} onclick={() => (portee = 'tout')}>Toute l’analyse</button>
      <button type="button" aria-pressed={surLeChoix} disabled={!dossierChoisi} onclick={() => (portee = 'choix')}>
        {dossierChoisi ? `Dossier choisi : ${dossierChoisi.nom}` : 'Dossier choisi : aucun'}
      </button>
    </div>
    {#if espace.repartition}
      <TypesAges repartition={espace.repartition} {mesure} />
    {:else if espace.erreurRepartition}
      <p class="attention">{espace.erreurRepartition}</p>
      <Bouton petit onclick={() => void espace.repartir(dossierDesTypes, mesure)}>Relire</Bouton>
    {:else}
      <p class="discret">Lecture du dossier…</p>
      {#if tacheDesTypes}
        {#key tacheDesTypes.id}
          <TacheEnCours tache={tacheDesTypes} {signaler} />
        {/key}
      {/if}
    {/if}
  {/if}

  {#if espace.coches.size > 0}
    <BarreDuMenage
      total={espace.totalCoche}
      coches={espace.coches.size}
      desactive={occupe || espace.apercuEnCours}
      enPreparation={espace.apercuEnCours}
      erreur={espace.erreurDuMenage}
      surDecocher={() => espace.toutDecocher()}
      surPreparer={() => void espace.preparerLeMenage()}
    />
  {/if}
{/if}

{#if espace.apercu}
  <ApercuDuMenage
    apercu={espace.apercu}
    {mesure}
    fermer={() => (espace.apercu = null)}
    surAccord={() => void espace.mettreALaCorbeille()}
  />
{/if}
{#if espace.bilanDuMenage}
  <BilanDuMenage bilan={espace.bilanDuMenage} {mesure} fermer={() => (espace.bilanDuMenage = null)} />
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

  .choix,
  .tete {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 16px;
    margin-bottom: 10px;
  }

  .choix {
    min-height: 34px;
    margin-top: 10px;
  }

  .choix p {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  nav {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }

  .etape {
    max-width: 260px;
    padding: 4px 6px;
    overflow: hidden;
    border: 0;
    background: none;
    color: var(--cyan);
    font: 500 13px var(--police);
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .etape[aria-current] {
    color: var(--texte);
  }

  .vues {
    display: flex;
    flex-wrap: wrap;
  }

  .vues button {
    max-width: 420px;
    padding: 5px 14px;
    overflow: hidden;
    border: 1px solid var(--ligne);
    background: none;
    color: var(--texte-2);
    font: 500 13px var(--police);
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .vues button[aria-pressed='true'] {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  .vues button:disabled {
    cursor: default;
    opacity: 0.6;
  }

  .portee {
    margin-bottom: 14px;
  }

  .legende {
    min-height: 1.5em;
    margin: 6px 0 14px;
    font-size: 12px;
  }

  .legende strong {
    color: var(--texte);
  }

  .defile {
    position: relative;
    max-height: 460px;
    overflow: auto;
  }

  thead th {
    position: sticky;
    z-index: 2;
    top: 0;
    background: var(--panneau);
  }

  tr.choisie {
    background: color-mix(in srgb, var(--cyan) 14%, transparent);
    box-shadow: inset 3px 0 0 var(--cyan);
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

  .cocher {
    width: 24px;
    padding-right: 6px;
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

  button.ouvrir,
  button.feuille {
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
