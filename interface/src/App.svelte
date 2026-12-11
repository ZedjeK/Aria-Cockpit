<!--
  La fenêtre d'Aria Cockpit : le socle (Fenetre) apporte le menu latéral, le décor, la barre de titre, le bandeau
  de mise à jour, le Journal et les Paramètres ; l'appli donne son logo, ses familles de pages, ses pastilles d'état
  et ses pages.
-->
<script lang="ts">
  import { Fenetre, type Famille, type MotifFond, type Pastille } from 'aria-interface';
  import { etat } from './analyse.svelte';
  import { carte } from './carte.svelte';
  import logo from './logo.svg';
  import Diagnostic from './pages/Diagnostic.svelte';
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
  // Dès l'ouverture : un assistant interrompu doit se voir sans aller le chercher.
  $effect(() => {
    void interruption.lire();
  });

  // Le socle garde le défilement d'une page à l'autre : sans ceci, on arrive sur une page là où la précédente en était.
  // Contournement de ZedjeK/Aria-Modele#205 : à retirer quand le socle remontera de lui-même.
  const enHaut = (repere: HTMLElement) => repere.parentElement?.scrollTo(0, 0);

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

<Fenetre {logo} {familles} {pastilles} {motif}>
  {#snippet contenu(page, outils)}
    {#key page}<span hidden {@attach enHaut}></span>{/key}
    {#if page === 'monpc'}
      <MonPc signaler={outils.signaler} ouvrir={outils.ouvrir} />
    {:else if page === 'diagnostic'}
      <Diagnostic signaler={outils.signaler} />
    {:else if page === 'optimisation'}
      <Optimisation signaler={outils.signaler} />
    {:else if page === 'reglagegpu'}
      <ReglageGpu />
    {:else if page === 'misesajour'}
      <MisesAJour />
    {:else if page === 'nettoyage'}
      <Nettoyage />
    {:else if page === 'restauration'}
      <Restauration signaler={outils.signaler} />
    {/if}
  {/snippet}
</Fenetre>
