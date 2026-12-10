<!--
  « Mon PC » : ce qu'il y a dans la machine, rubrique par rubrique, et combien de points sont conformes. Lecture seule.
-->
<script lang="ts">
  import { ASavoir, Bouton, Jauge, Panneau } from 'aria-interface';
  import { etat } from '../analyse.svelte';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();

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
    {#if etat.analyse}<span class="discret">Analysé à {etat.heure}</span>{/if}
    <Bouton genre="principal" desactive={etat.enCours} onclick={() => etat.analyser(true, signaler)}>
      {etat.enCours ? 'Analyse en cours…' : 'Relancer l’analyse'}
    </Bouton>
  </div>
</Panneau>

{#if etat.analyse}
  <Panneau titre="Conformité">
    <Jauge
      etiquette="Points"
      fraction={constats.length > 0 ? conformes / constats.length : null}
      mesure={`${conformes} conformes sur ${constats.length}`}
    />
    <p class="discret">
      {aCorriger === 0 ? 'Rien à corriger.' : `${aCorriger} à corriger.`} Le détail est sur la page Diagnostic.
    </p>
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
  }
</style>
