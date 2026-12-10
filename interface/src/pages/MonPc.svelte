<!--
  « Mon PC » : ce qu'il y a dans la machine, rubrique par rubrique. Lecture seule.
-->
<script lang="ts">
  import { ASavoir, Bouton, Panneau, messageErreur } from 'aria-interface';
  import { analyserPc, type Analyse } from '../api';

  interface Props {
    /** La dernière analyse, gardée d'une page à l'autre. */
    analyse: Analyse | null;
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { analyse = $bindable(), signaler }: Props = $props();
  let enCours = $state(false);

  const heure = $derived(
    analyse ? new Date(analyse.quand).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' }) : '',
  );

  async function analyser(relancer: boolean) {
    enCours = true;
    try {
      analyse = await analyserPc(relancer);
    } catch (e) {
      signaler(messageErreur(e), true);
    } finally {
      enCours = false;
    }
  }

  $effect(() => {
    if (analyse === null) void analyser(false);
  });
</script>

<h1>Mon PC</h1>
<p class="sous-titre">Ce qu'il y a dans ta machine, tel que Windows et le pilote le disent.</p>

<Panneau titre="Fiche du PC" accentue>
  {#if analyse}
    <table>
      <tbody>
        {#each analyse.rubriques as rubrique (rubrique.titre)}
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
    <p class="discret">{enCours ? 'Analyse en cours, quelques secondes…' : 'Pas encore d’analyse.'}</p>
  {/if}
  <div class="actions">
    {#if analyse}<span class="discret">Analysé à {heure}</span>{/if}
    <Bouton genre="principal" desactive={enCours} onclick={() => analyser(true)}>
      {enCours ? 'Analyse en cours…' : 'Relancer l’analyse'}
    </Bouton>
  </div>
</Panneau>

{#if analyse && analyse.profil.avertissements.length > 0}
  <ASavoir>
    Tout n'a pas pu être lu :
    <ul>
      {#each analyse.profil.avertissements as avertissement, i (i)}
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
