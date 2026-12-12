<!--
  « Mon PC » : ce qu'il y a dans la machine, rubrique par rubrique, et combien de points sont conformes. Lecture seule.
-->
<script lang="ts">
  import { ASavoir, Bouton, Jauge, Panneau } from 'aria-interface';
  import { messageErreur } from 'aria-interface';
  import { etat } from '../analyse.svelte';
  import { exporterLaFiche } from '../api';
  import { carte } from '../carte.svelte';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
    ouvrir: (page: string) => boolean;
  }

  let { signaler, ouvrir }: Props = $props();
  let masquer = $state(true);
  let exportEnCours = $state(false);

  async function exporter() {
    exportEnCours = true;
    try {
      signaler(`Fiche écrite et ouverte : ${await exporterLaFiche(masquer)}`);
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      exportEnCours = false;
    }
  }

  const constats = $derived(etat.analyse?.constats ?? []);
  const conformes = $derived(constats.filter((c) => c.gravite === 'conforme').length);
  const aCorriger = $derived(constats.filter((c) => c.gravite === 'attention' || c.gravite === 'critique').length);

  $effect(() => {
    if (etat.analyse === null) void etat.analyser(false, signaler);
  });
</script>

<h1>Mon PC</h1>
<p class="sous-titre">Ce qu'il y a dans ta machine, et si tout est réglé comme il faut.</p>

<Panneau titre="Fiche du PC" accentue>
  {#if etat.analyse}
    <table>
      <tbody>
        {#each etat.analyse.rubriques as rubrique (rubrique.titre)}
          <tr>
            <th scope="row">{rubrique.titre}</th>
            <td>
              <strong>{rubrique.principal}</strong>
              {#each rubrique.details as detail, i (i)}
                <span class="discret">{detail}</span>
              {/each}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="discret">{etat.enCours ? 'Analyse en cours, quelques secondes…' : 'Pas encore d’analyse.'}</p>
  {/if}
  <div class="actions">
    <label>
      <input type="checkbox" bind:checked={masquer} />
      Masquer les infos personnelles
    </label>
    {#if etat.analyse}<span class="discret">Analysé à {etat.heure}</span>{/if}
    <Bouton desactive={etat.enCours || exportEnCours} onclick={() => etat.analyser(true, signaler)}>
      {etat.enCours ? 'Analyse en cours…' : 'Relancer l’analyse'}
    </Bouton>
    <Bouton genre="principal" desactive={!etat.analyse || exportEnCours} onclick={exporter}>
      Exporter en HTML
    </Bouton>
  </div>
</Panneau>

{#if carte.mesures.length > 0}
  <Panneau titre="Carte graphique en direct">
    <ul class="mesures">
      {#each carte.mesures as mesure (mesure.cle)}
        <li class:chaud={mesure.chaud}>
          <span class="libelle">{mesure.libelle}</span>
          <strong>{mesure.valeur} {mesure.unite}</strong>
          <meter min="0" max="1" value={mesure.part} aria-label={mesure.libelle}></meter>
          <span class="discret">{mesure.detail}</span>
        </li>
      {/each}
    </ul>
  </Panneau>
{/if}

{#if etat.analyse}
  <Panneau titre="Conformité">
    <Jauge
      etiquette="Points"
      fraction={constats.length > 0 ? conformes / constats.length : null}
      mesure={`${conformes} conformes sur ${constats.length}`}
    />
    <p class="discret">{aCorriger === 0 ? 'Rien à corriger.' : `${aCorriger} à corriger.`}</p>
    <div class="actions">
      <Bouton onclick={() => ouvrir('diagnostic')}>Voir le diagnostic</Bouton>
    </div>
  </Panneau>
{/if}

{#if etat.analyse && etat.analyse.profil.avertissements.length > 0}
  <ASavoir>
    Tout n'a pas pu être lu :
    <ul>
      {#each etat.analyse.profil.avertissements as avertissement, i (i)}
        <li>{avertissement}</li>
      {/each}
    </ul>
  </ASavoir>
{/if}

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 9px 10px 9px 0;
    border-bottom: 1px solid var(--ligne);
    text-align: left;
    vertical-align: top;
  }

  th {
    width: 24%;
    font-weight: 400;
    color: var(--texte-2);
  }

  td strong,
  td span {
    display: block;
  }

  td strong {
    font-weight: 700;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 14px;
    margin-top: 16px;
    flex-wrap: wrap;
  }

  label {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-right: auto;
    font-size: 13px;
  }

  .mesures {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .mesures li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
  }

  .libelle {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--texte-2);
  }

  .mesures strong {
    font: 700 22px var(--police-code);
  }

  .chaud strong {
    color: var(--orange);
  }

  meter {
    width: 100%;
    height: 10px;
    border: 0;
    background: var(--ligne);
  }

  meter::-webkit-meter-bar {
    border: 0;
    border-radius: 0;
    background: var(--ligne);
  }

  meter::-webkit-meter-optimum-value {
    background: var(--cyan);
  }

  .chaud meter::-webkit-meter-optimum-value {
    background: var(--orange);
  }
</style>
