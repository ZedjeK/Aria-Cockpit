<!-- Les critères d'une recherche dans l'analyse. Rust vérifie ce qui est écrit, et dit quoi corriger. -->
<script lang="ts">
  import { Bouton } from 'aria-interface';
  import type { EtapeEspace } from '../api';
  import { AUCUNE_RECHERCHE, UNITES, type SaisieRecherche } from '../espace';

  interface Props {
    saisie: SaisieRecherche;
    /** Le dossier où chercher ; rien pour toute l'analyse. */
    dans: EtapeEspace | null;
    /** Celui qu'une autre vue a choisi : on peut chercher dedans. */
    dossierChoisi: EtapeEspace | undefined;
    /** Les types de fichiers que l'analyse contient. */
    familles: readonly string[];
    desactive: boolean;
    surChercher: () => void;
  }

  let { saisie = $bindable(), dans = $bindable(), dossierChoisi, familles, desactive, surChercher }: Props = $props();
  const uid = $props.id();
  const proposee = $derived(dans ?? dossierChoisi);

  function basculer(famille: string) {
    saisie.familles = saisie.familles.includes(famille)
      ? saisie.familles.filter((f) => f !== famille)
      : [...saisie.familles, famille];
  }

  function envoyer(e: SubmitEvent) {
    e.preventDefault();
    if (!desactive) surChercher();
  }
</script>

<form onsubmit={envoyer}>
  <label for="{uid}-nom">Nom</label>
  <div class="rang">
    <input
      id="{uid}-nom"
      class="nom"
      type="text"
      placeholder={saisie.expression ? '^IMG_\\d+' : 'facture ; *.mkv'}
      spellcheck="false"
      aria-describedby="{uid}-aide"
      bind:value={saisie.nom}
    />
    <label class="case"><input type="checkbox" bind:checked={saisie.expression} /> Expression régulière</label>
  </div>
  <p id="{uid}-aide" class="aide discret">
    {saisie.expression
      ? 'Le nom doit contenir ce que décrit l’expression, majuscules ou non.'
      : 'Un morceau du nom suffit. « * » remplace n’importe quels caractères, « ? » un seul. Sépare plusieurs noms par « ; ».'}
  </p>

  <label for="{uid}-quoi">Chercher</label>
  <select id="{uid}-quoi" bind:value={saisie.quoi}>
    <option value="fichiers">Des fichiers</option>
    <option value="dossiers">Des dossiers</option>
    <option value="tout">Les deux</option>
  </select>

  <span>Taille</span>
  <div class="rang">
    <span class="discret">de</span>
    <input type="number" min="0" step="any" aria-label="Taille minimum" bind:value={saisie.min} />
    <select aria-label="Unité de la taille minimum" bind:value={saisie.uniteMin}>
      {#each UNITES as u (u.nom)}<option value={u.octets}>{u.nom}</option>{/each}
    </select>
    <span class="discret">à</span>
    <input type="number" min="0" step="any" aria-label="Taille maximum" bind:value={saisie.max} />
    <select aria-label="Unité de la taille maximum" bind:value={saisie.uniteMax}>
      {#each UNITES as u (u.nom)}<option value={u.octets}>{u.nom}</option>{/each}
    </select>
  </div>

  <span>Dernière modification</span>
  <div class="rang">
    <span class="discret">du</span>
    <input type="date" aria-label="Modifié à partir du" bind:value={saisie.depuis} />
    <span class="discret">au</span>
    <input type="date" aria-label="Modifié jusqu’au" bind:value={saisie.jusqua} />
  </div>

  {#if saisie.quoi === 'fichiers' && familles.length > 0}
    <span>Types</span>
    <div class="rang" role="group" aria-label="Types de fichiers">
      {#each familles as f (f)}
        <button type="button" class="choix" aria-pressed={saisie.familles.includes(f)} onclick={() => basculer(f)}>{f}</button>
      {/each}
    </div>
  {/if}

  <span>Où</span>
  <div class="rang" role="group" aria-label="Où chercher">
    <button type="button" class="choix" aria-pressed={dans === null} onclick={() => (dans = null)}>Toute l’analyse</button>
    <button
      type="button"
      class="choix"
      aria-pressed={dans !== null}
      disabled={!proposee}
      onclick={() => (dans = proposee ?? null)}
    >
      {proposee ? `Dans ${proposee.nom}` : 'Dans le dossier choisi : aucun'}
    </button>
  </div>

  <div class="actions">
    <Bouton type="submit" {desactive}>Chercher</Bouton>
    <Bouton genre="discret" {desactive} onclick={() => (saisie = { ...AUCUNE_RECHERCHE })}>Effacer les critères</Bouton>
  </div>
</form>

<style>
  form {
    display: grid;
    grid-template-columns: minmax(150px, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 10px 16px;
    font-size: 13px;
  }

  .rang {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }

  .nom {
    flex: 1 1 220px;
    min-width: 0;
    font-family: var(--police-code);
  }

  input[type='number'] {
    width: 90px;
  }

  input[type='date'] {
    color-scheme: dark;
  }

  .case {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }

  .aide,
  .actions {
    grid-column: 2;
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 4px;
  }

  select {
    justify-self: start;
  }

  .choix {
    padding: 4px 10px;
    border: 1px solid var(--ligne);
    background: none;
    color: var(--texte-2);
    font: 500 12px var(--police);
    cursor: pointer;
  }

  .choix[aria-pressed='true'] {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  .choix:disabled {
    cursor: default;
    opacity: 0.6;
  }

  .choix:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: 2px;
  }

  @media (max-width: 900px) {
    form {
      grid-template-columns: minmax(0, 1fr);
      gap: 6px;
    }

    .aide,
    .actions {
      grid-column: 1;
    }
  }
</style>
