<!--
  « Diagnostic » : les vérifications, ce qui est à corriger d'abord. Rien n'est modifié ; la seule action est de
  redémarrer dans le BIOS, après confirmation.
-->
<script lang="ts">
  import { Bouton, Dialogue, Panneau, messageErreur } from 'aria-interface';
  import { etat } from '../analyse.svelte';
  import { redemarrerDansLeBios, type Constat, type Gravite } from '../api';

  interface Props {
    signaler: (texte: string, erreur?: boolean) => void;
  }

  let { signaler }: Props = $props();
  let confirmer = $state(false);

  const libelles: Record<Gravite, string> = {
    critique: 'urgent',
    attention: 'à corriger',
    info: 'pour info',
    conforme: 'conforme',
  };

  const groupes = $derived.by(() => {
    const constats = etat.analyse?.constats ?? [];
    const de = (...gravites: Gravite[]) => constats.filter((c) => gravites.includes(c.gravite));
    const trier = (a: Constat, b: Constat) => Number(b.gravite === 'critique') - Number(a.gravite === 'critique');
    return [
      { titre: 'À corriger', constats: de('critique', 'attention').sort(trier), accentue: true },
      { titre: 'Pour info', constats: de('info'), accentue: false },
      { titre: 'Conformes', constats: de('conforme'), accentue: false },
    ].filter((g) => g.constats.length > 0);
  });
  const total = $derived(etat.analyse?.constats.length ?? 0);
  const bios = $derived(etat.analyse?.constats.some((c) => c.bios) ?? false);

  async function redemarrer() {
    confirmer = false;
    try {
      await redemarrerDansLeBios();
      signaler('Le PC redémarre dans 10 secondes, droit sur le BIOS.');
    } catch (e) {
      signaler(messageErreur(e), true);
    }
  }

  $effect(() => {
    if (etat.analyse === null) void etat.analyser(false, signaler);
  });
</script>

<h1>Diagnostic</h1>
<p class="sous-titre">
  {total > 0 ? `${total} vérifications du matériel, du pilote et de Windows.` : 'Le matériel, le pilote et Windows.'}
</p>

<div class="actions">
  {#if etat.analyse}<span class="discret">Analysé à {etat.heure}</span>{/if}
  <Bouton genre="principal" desactive={etat.enCours} onclick={() => etat.analyser(true, signaler)}>
    {etat.enCours ? 'Analyse en cours…' : 'Relancer le diagnostic'}
  </Bouton>
</div>

{#each groupes as groupe (groupe.titre)}
  <Panneau titre={`${groupe.titre} (${groupe.constats.length})`} accentue={groupe.accentue}>
    <ul class="constats">
      {#each groupe.constats as constat, i (`${constat.id}-${i}`)}
        <li>
          <div class="tete">
            <strong>{constat.titre}</strong>
            <span class={`marque ${constat.gravite}`}>{libelles[constat.gravite]}</span>
          </div>
          {#if constat.detail}<p class="discret">{constat.detail}</p>{/if}
          {#if constat.conseil}<p>{constat.conseil}</p>{/if}
          {#if constat.etapes.length > 0}
            <ul class="etapes">
              {#each constat.etapes as etape, rang (rang)}
                <li class="code">{etape}</li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  </Panneau>
{/each}

{#if etat.analyse && bios}
  <Panneau titre="Accès au BIOS">
    <p class="discret">{etat.analyse.accesBios} Aria ne fait pas ces réglages à ta place.</p>
    {#if etat.analyse.redemarrageBiosPossible}
      <div class="actions">
        <Bouton onclick={() => (confirmer = true)}>Redémarrer dans le BIOS</Bouton>
      </div>
    {/if}
  </Panneau>
{/if}

{#if confirmer}
  <Dialogue titre="Redémarrer dans le BIOS ?" fermer={() => (confirmer = false)}>
    <p>Le PC redémarre dans 10 secondes et s'ouvre directement sur le BIOS. Enregistre ton travail avant.</p>
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmer = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={redemarrer}>Redémarrer</Bouton>
    {/snippet}
  </Dialogue>
{/if}

<style>
  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 14px;
    margin: 12px 0;
  }

  .constats,
  .etapes {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .constats > li {
    padding: 10px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .constats p {
    margin: 4px 0 0;
    font-size: 13px;
  }

  .etapes {
    margin-top: 6px;
    font-size: 12px;
    color: var(--texte-2);
  }

  .etapes li {
    white-space: pre-wrap;
  }

  .tete {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 14px;
  }

  .marque {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    white-space: nowrap;
    color: var(--texte-2);
  }

  .marque.critique {
    color: var(--rouge);
  }

  .marque.attention {
    color: var(--orange);
  }

  .marque.info {
    color: var(--bleu);
  }

  .marque.conforme {
    color: var(--cyan);
  }
</style>
