<!--
  « Tester le banc d'essai » : le bouton, puis le bilan et son rapport à copier. La carte « en cours » du socle montre
  l'avancement et porte « Annuler ».
-->
<script lang="ts">
  import { Bouton, Panneau, messageErreur } from 'aria-interface';
  import { presentation, tonDuVerdict } from '../essai-banc';
  import { essai } from '../essai-banc.svelte';
  import Bulle from './Bulle.svelte';

  interface Props {
    surBatterie: boolean;
  }

  let { surBatterie }: Props = $props();

  let copie = $state('');

  function tester() {
    copie = '';
    void essai.tester();
  }

  async function copier(rapport: string) {
    try {
      await navigator.clipboard.writeText(rapport);
      copie = 'Rapport copié. Rien d’identifiant n’y figure.';
    } catch (e) {
      copie = messageErreur(e);
    }
  }
</script>

<Panneau titre="Tester le banc d’essai">
  <p>
    Pour savoir d’où vient un problème : le banc, le pilote ou le réglage de ta carte. Six contrôles courts, environ deux
    minutes, sans changer aucun réglage.
  </p>
  <p class="discret">
    Ferme tes jeux et ton IA locale, puis ne touche à rien. Le dernier contrôle prend tout l’écran une vingtaine de
    secondes ; Échap l’arrête. Si tu étais sur une autre fenêtre, il te demande d’abord un clic.
    {#if surBatterie}Le PC est sur batterie : branche-le, sinon la carte est bridée.{/if}
  </p>
  <div class="actions">
    <Bouton desactive={essai.enCours} onclick={tester}>
      {essai.enCours ? 'Test en cours…' : essai.bilan ? 'Refaire le test' : 'Tester le banc d’essai'}
    </Bouton>
  </div>
</Panneau>

{#if essai.erreur}
  <div role="alert"><Bulle ton="erreur" genre="Test impossible" titre={essai.erreur} /></div>
{/if}

{#if essai.bilan}
  {@const bilan = essai.bilan}
  {@const { ton, genre } = presentation(bilan.conclusion)}
  <Bulle {ton} {genre} titre={bilan.titre} annonce>
    <p class="phrase">{bilan.explication}</p>
    <ul>
      {#each bilan.lignes as l (l.nom)}
        <li>
          <strong>{l.nom}</strong>
          <span class="verdict {tonDuVerdict(l.verdict)}">{l.libelle}</span>
          <span class="detail">{l.detail}</span>
        </li>
      {/each}
    </ul>
    <div class="actions">
      <Bouton petit onclick={() => void copier(bilan.rapport)}>Copier le rapport</Bouton>
    </div>
    <p class="phrase" role="status">{copie}</p>
  </Bulle>
{/if}

<style>
  .phrase {
    margin: 0;
    color: var(--texte-2);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }

  /* Les verdicts s'alignent d'une ligne à l'autre. */
  strong {
    min-width: 8.5em;
  }

  .detail {
    flex: 1 1 260px;
    min-width: 0;
    color: var(--texte-2);
    overflow-wrap: anywhere;
  }

  .verdict {
    padding: 1px 8px;
    border: 1px solid var(--texte-2);
    font-size: 12px;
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

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 6px;
  }
</style>
