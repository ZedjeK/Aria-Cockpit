<!--
  La fenêtre d'Aria Cockpit : le socle (Fenetre) apporte le menu latéral, le décor, la barre de titre, le bandeau
  de mise à jour, le Journal et les Paramètres ; l'appli donne son logo, ses familles de pages, ses pastilles d'état
  et ses pages.
-->
<script lang="ts">
  import { Fenetre, type Famille, type MotifFond, type Pastille } from 'aria-interface';
  import type { Analyse } from './api';
  import logo from './logo.svg';
  import MonPc from './pages/MonPc.svelte';

  const familles: Famille[] = [{ titre: 'Comprendre', pages: [{ id: 'monpc', titre: 'Mon PC' }] }];

  let analyse = $state<Analyse | null>(null);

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

  const pastilles: Pastille[] = $derived([
    {
      nom: 'Analyse',
      detail: analyse === null ? 'à faire' : 'faite',
      ton: analyse === null ? 'repos' : 'actif',
    },
  ]);
</script>

<Fenetre {logo} {familles} {pastilles} {motif}>
  {#snippet contenu(page, outils)}
    {#if page === 'monpc'}
      <MonPc bind:analyse signaler={outils.signaler} />
    {/if}
  {/snippet}
</Fenetre>
