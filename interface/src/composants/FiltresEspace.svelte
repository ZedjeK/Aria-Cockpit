<!-- Ce que la prochaine analyse laisse de côté. Rust vérifie ce qui est écrit, et dit quoi corriger. -->
<script lang="ts">
  import { Bouton } from 'aria-interface';
  import { AGES_MIN, AUCUN_FILTRE, TAILLES_MIN, lireLaSaisie, resumeDesFiltres, type SaisieFiltres } from '../espace';

  interface Props {
    saisie: SaisieFiltres;
    desactive: boolean;
  }

  let { saisie = $bindable(), desactive }: Props = $props();
  const uid = $props.id();
  let ouverts = $state(false);
  const actifs = $derived(resumeDesFiltres(lireLaSaisie(saisie)).length);
</script>

<button type="button" class="titre" aria-expanded={ouverts} aria-controls="{uid}-champs" onclick={() => (ouverts = !ouverts)}>
  <span class="fleche" class:ouverte={ouverts} aria-hidden="true">▸</span>
  Filtres{actifs > 0 ? ` (${actifs})` : ''}
</button>

<div id="{uid}-champs" hidden={!ouverts}>
  <p class="discret">Pour la prochaine analyse. Sépare les noms par une virgule ; « * » remplace n’importe quels caractères.</p>
  <div class="champs">
    <label for="{uid}-exclure">Ignorer ces dossiers et fichiers</label>
    <input id="{uid}-exclure" type="text" placeholder="node_modules, *.iso" spellcheck="false" disabled={desactive} bind:value={saisie.exclure} />
    <label for="{uid}-inclure">Ne compter que ces fichiers</label>
    <input id="{uid}-inclure" type="text" placeholder="*.mkv, *.mp4" spellcheck="false" disabled={desactive} bind:value={saisie.inclure} />
    <label for="{uid}-expression">Nom qui suit cette expression régulière</label>
    <input id="{uid}-expression" type="text" placeholder="^IMG_\d+" spellcheck="false" disabled={desactive} bind:value={saisie.expression} />
    <label for="{uid}-taille">Taille</label>
    <select id="{uid}-taille" disabled={desactive} bind:value={saisie.tailleMin}>
      {#each TAILLES_MIN as t (t.valeur)}<option value={t.valeur}>{t.titre}</option>{/each}
    </select>
    <label for="{uid}-age">Dernière modification</label>
    <select id="{uid}-age" disabled={desactive} bind:value={saisie.ageMinJours}>
      {#each AGES_MIN as a (a.valeur)}<option value={a.valeur}>{a.titre}</option>{/each}
    </select>
  </div>
  <Bouton petit desactive={desactive || actifs === 0} onclick={() => (saisie = { ...AUCUN_FILTRE })}>Effacer les filtres</Bouton>
</div>

<style>
  .titre {
    margin-top: 10px;
    padding: 6px 4px;
    border: 0;
    background: none;
    color: var(--texte);
    font: 500 14px var(--police);
    cursor: pointer;
  }

  .titre:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: 2px;
  }

  .fleche {
    display: inline-block;
    width: 14px;
    color: var(--cyan);
  }

  .ouverte {
    transform: rotate(90deg);
  }

  .champs {
    display: grid;
    grid-template-columns: minmax(180px, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 8px 16px;
    margin-bottom: 12px;
    font-size: 13px;
  }

  input {
    font-family: var(--police-code);
  }

  select {
    justify-self: start;
  }

  @media (max-width: 720px) {
    .champs {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
