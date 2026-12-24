<!--
  La fenêtre d'Aria Cockpit : le socle (Fenetre) apporte le menu latéral, le décor, la barre de titre, le bandeau
  de mise à jour, le Journal et les Paramètres ; l'appli donne son logo, ses familles de pages, ses pastilles d'état
  et ses pages.
-->
<script lang="ts">
  import {
    Case,
    Fenetre,
    Panneau,
    visibilite,
    type Famille,
    type MotifFond,
    type Pastille,
    type ReglagesAppli,
  } from 'aria-interface';
  import { etat } from './analyse.svelte';
  import { carte } from './carte.svelte';
  import EcranEnCours from './composants/EcranEnCours.svelte';
  import { enCours } from './en-cours.svelte';
  import { ANALYSE_A_L_OUVERTURE, analyseALOuverture, espace } from './espace.svelte';
  import logo from './logo.svg';
  import Diagnostic from './pages/Diagnostic.svelte';
  import EspaceDisque from './pages/EspaceDisque.svelte';
  import MisesAJour from './pages/MisesAJour.svelte';
  import MonPc from './pages/MonPc.svelte';
  import Nettoyage from './pages/Nettoyage.svelte';
  import Optimisation from './pages/Optimisation.svelte';
  import ReglageGpu from './pages/ReglageGpu.svelte';
  import { interruption } from './interruption.svelte';
  import Restauration from './pages/Restauration.svelte';

  const familles: Famille[] = [
    {
      titre: 'Comprendre',
      pages: [
        { id: 'monpc', titre: 'Mon PC' },
        { id: 'diagnostic', titre: 'Diagnostic' },
      ],
    },
    {
      titre: 'Optimiser',
      pages: [
        { id: 'optimisation', titre: 'Optimisation' },
        { id: 'reglagegpu', titre: 'Réglage GPU' },
      ],
    },
    {
      titre: 'Entretien',
      pages: [
        { id: 'misesajour', titre: 'Mises à jour' },
        { id: 'nettoyage', titre: 'Nettoyage' },
        { id: 'espace', titre: 'Espace disque' },
        { id: 'restauration', titre: 'Restauration' },
      ],
    },
  ];

  // Balayage horizontal : un faisceau traverse la zone et allume un point orange derrière lui.
  const motif: MotifFond = ({ contexte, x, y, taille, couleur, ratio }) => {
    contexte.globalAlpha = 0.35;
    contexte.fillStyle = couleur;
    contexte.fillRect(x, y - 24 * ratio, 1.5 * ratio, 48 * ratio);
    contexte.globalAlpha = 0.55;
    contexte.fillStyle = '#ff8a1f';
    contexte.beginPath();
    contexte.arc(x - 14 * ratio, y, taille, 0, Math.PI * 2);
    contexte.fill();
  };

  const aCorriger = $derived(
    etat.analyse?.constats.filter((c) => c.gravite === 'attention' || c.gravite === 'critique').length ?? null,
  );
  $effect(() => carte.suivre());
  $effect(() => enCours.noter());
  $effect(() => enCours.suivre());
  // Dès l'ouverture : un assistant interrompu doit se voir sans aller le chercher.
  $effect(() => {
    void interruption.lire();
  });

  /** Fenêtre cachée depuis ce temps : l'analyse de l'espace disque rend sa mémoire. */
  const GARDER_CACHEE_MS = 15 * 60 * 1000;
  $effect(() => {
    if (visibilite.visible || !espace.bilan) return;
    const minuterie = setTimeout(() => void espace.oublier(), GARDER_CACHEE_MS);
    return () => clearTimeout(minuterie);
  });

  const pastilles: Pastille[] = $derived([
    {
      nom: 'GPU',
      detail: interruption.vue ? 'assistant interrompu' : carte.resume || 'pas de mesure',
      ton:
        interruption.vue || carte.mesures.some((m) => m.chaud) ? 'attention' : carte.mesures.length > 0 ? 'actif' : 'repos',
    },
    {
      nom: 'Diagnostic',
      detail: aCorriger === null ? 'à faire' : aCorriger === 0 ? 'rien à corriger' : `${aCorriger} à corriger`,
      ton: aCorriger === null ? 'repos' : aCorriger === 0 ? 'actif' : 'attention',
    },
  ]);
</script>

{#snippet parametres(reglages: ReglagesAppli)}
  <Panneau titre="Espace disque">
    <Case
      cochee={analyseALOuverture(reglages.lire(ANALYSE_A_L_OUVERTURE))}
      onchange={(cochee) => reglages.ecrire(ANALYSE_A_L_OUVERTURE, cochee)}
      aide="Une fois par lancement, jamais au démarrage de l’appli. Lecture seule."
    >
      Analyser tout le PC à la première ouverture de la page
    </Case>
  </Panneau>
{/snippet}

<!-- Derrière l'écran « en cours », la page ne reçoit ni clic ni touche. -->
<div class="appli" inert={enCours.tache !== undefined}>
  <Fenetre {logo} {familles} {pastilles} {motif} {parametres}>
    {#snippet contenu(page, outils)}
      {#if page === 'monpc'}
        <MonPc signaler={outils.signaler} ouvrir={outils.ouvrir} />
      {:else if page === 'diagnostic'}
        <Diagnostic signaler={outils.signaler} />
      {:else if page === 'optimisation'}
        <Optimisation signaler={outils.signaler} />
      {:else if page === 'reglagegpu'}
        <ReglageGpu signaler={outils.signaler} />
      {:else if page === 'misesajour'}
        <MisesAJour />
      {:else if page === 'nettoyage'}
        <Nettoyage />
      {:else if page === 'espace'}
        <EspaceDisque reglages={outils.reglages} signaler={outils.signaler} />
      {:else if page === 'restauration'}
        <Restauration signaler={outils.signaler} />
      {/if}
    {/snippet}
  </Fenetre>
</div>

{#if enCours.tache}
  <EcranEnCours tache={enCours.tache} />
{/if}

<style>
  .appli {
    height: 100%;
  }
</style>
