<!-- Ce que pèsent les types de fichiers et les tranches d'âge. Une famille s'ouvre sur ses extensions. -->
<script lang="ts">
  import { Panneau, octetsLisibles } from 'aria-interface';
  import type { PartEspace, RepartitionEspace } from '../api';
  import { pourcentage } from '../espace';

  interface Props {
    repartition: RepartitionEspace;
    mesure: 'taille' | 'place';
  }

  let { repartition, mesure }: Props = $props();
  let ouvertes = $state<Record<string, boolean>>({});

  /** Les tranches d'âge à partir d'un an, dans l'ordre que Rust donne (`TRANCHES`, dans releve.rs). */
  const DEPUIS_UN_AN = { debut: 3, fin: 6 };

  const nombre = new Intl.NumberFormat('fr-FR');
  const somme = (parts: readonly PartEspace[]): number => parts.reduce((s, p) => s + p[mesure], 0);
  const total = $derived(somme(repartition.ages));
  const dormant = $derived(somme(repartition.ages.slice(DEPUIS_UN_AN.debut, DEPUIS_UN_AN.fin)));
  const plusLourde = (parts: readonly PartEspace[]): number => Math.max(1, ...parts.map((p) => p[mesure]));
</script>

{#snippet mesures(p: PartEspace, maximum: number)}
  <span class="barre" aria-hidden="true"><i style:width={`${(p[mesure] / maximum) * 100}%`}></i></span>
  <span class="chiffre forte">{octetsLisibles(p[mesure])}</span>
  <span class="chiffre">{pourcentage(p[mesure], total)}</span>
  <span class="chiffre">{nombre.format(p.fichiers)} {p.fichiers > 1 ? 'fichiers' : 'fichier'}</span>
{/snippet}

{#if repartition.familles.length === 0}
  <p class="discret">Aucun fichier ici.</p>
{:else}
  <Panneau titre="Types de fichiers">
    <ul>
      {#each repartition.familles as f (f.nom)}
        <li>
          <button
            type="button"
            class="rangee"
            aria-expanded={ouvertes[f.nom] === true}
            onclick={() => (ouvertes[f.nom] = !ouvertes[f.nom])}
          >
            <span class="nom"><span class="fleche" class:ouverte={ouvertes[f.nom]} aria-hidden="true">▸</span>{f.nom}</span>
            {@render mesures(f, plusLourde(repartition.familles))}
          </button>
          {#if ouvertes[f.nom]}
            <ul class="extensions">
              {#each f.extensions as e (e.nom)}
                <li class="rangee">
                  <span class="nom code">{e.nom ? `.${e.nom}` : 'aucune'}</span>
                  {@render mesures(e, plusLourde(f.extensions))}
                </li>
              {/each}
              {#if f.extensions.length === 30}<li class="discret">Les 30 plus lourdes seulement.</li>{/if}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  </Panneau>

  <Panneau titre="Âge des fichiers">
    <p class="discret">
      {octetsLisibles(dormant)}, soit {pourcentage(dormant, total)}, n’ont pas été modifiés depuis plus d’un an.
    </p>
    <ul>
      {#each repartition.ages as a (a.nom)}
        <li class="rangee">
          <span class="nom">{a.nom}</span>
          {@render mesures(a, plusLourde(repartition.ages))}
        </li>
      {/each}
    </ul>
  </Panneau>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .extensions {
    padding: 0 0 8px;
  }

  .rangee {
    display: grid;
    grid-template-columns: minmax(150px, 1.2fr) minmax(60px, 2fr) 84px 72px 124px;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 30px;
    padding: 3px 6px;
    border: 0;
    border-bottom: 1px solid var(--ligne);
    background: none;
    color: var(--texte);
    font: 500 13px var(--police);
    text-align: left;
  }

  button.rangee {
    cursor: pointer;
  }

  button.rangee:focus-visible {
    outline: 2px solid var(--ambre);
    outline-offset: -2px;
  }

  .nom {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .extensions .nom {
    padding-left: 20px;
    font-size: 12px;
  }

  .fleche {
    display: inline-block;
    width: 12px;
    margin-right: 6px;
    text-align: center;
    color: var(--cyan);
  }

  .ouverte {
    transform: rotate(90deg);
  }

  .barre i {
    display: block;
    height: 10px;
    border-radius: 0 4px 4px 0;
    background: var(--bleu);
  }

  .extensions .barre i {
    height: 6px;
  }

  .chiffre {
    color: var(--texte-2);
    font: 400 12px var(--police-code);
    text-align: right;
    white-space: nowrap;
  }

  .forte {
    color: var(--texte);
  }
</style>
