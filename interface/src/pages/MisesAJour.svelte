<!--
  Les mises à jour : le pilote NVIDIA comparé au dernier Game Ready, et le BIOS. Aucune connexion ne part avant un clic ;
  rien ne s'installe ici sans une confirmation.
-->
<script lang="ts">
  import { ASavoir, Bouton, Dialogue, Panneau, messageErreur, octetsLisibles, ouvrirLien } from 'aria-interface';
  import {
    chercherLesMisesAJourApplis,
    chercherLesMisesAJourWindows,
    historiqueDeWindowsUpdate,
    installerLesMisesAJourApplis,
    installerLesMisesAJourWindows,
    notesDeVersionDUneAppli,
    situerLeBios,
    verifierLePiloteNvidia,
    type BilanApplis,
    type BilanWindowsUpdate,
    type HistoriqueWindowsUpdate,
    type MiseAJourWindows,
    type NotesAppli,
    type RechercheApplis,
    type VueBios,
    type VuePiloteNvidia,
  } from '../api';

  let pilote = $state<VuePiloteNvidia | null | undefined>(undefined);
  let bios = $state<VueBios | null>(null);
  let enCours = $state(false);
  let erreur = $state('');
  let retour = $state('');

  // Windows Update : la liste cherchée, ce qui est coché, le bilan de la dernière installation.
  let windows = $state<MiseAJourWindows[] | null>(null);
  let cochees = $state<Record<string, boolean>>({});
  let rechercheWindows = $state(false);
  let installationWindows = $state(false);
  let confirmerWindows = $state(false);
  let bilanWindows = $state<BilanWindowsUpdate | null>(null);
  let erreurWindows = $state('');
  let historique = $state<HistoriqueWindowsUpdate | null>(null);
  let chargementHistorique = $state(false);

  const aInstaller = $derived((windows ?? []).filter((m) => cochees[m.cle] === true));
  const tailleChoisie = $derived(aInstaller.reduce((somme, m) => somme + m.octets, 0));
  const aRedemarrer = $derived(aInstaller.some((m) => m.drapeaux.redemarrage));
  const risques = $derived(aInstaller.filter((m) => m.drapeaux.pilote || m.drapeaux.majeure || m.drapeaux.facultative));

  const ISSUE = {
    reussie: 'réussie',
    reussieAvecErreurs: 'réussie avec des erreurs',
    echouee: 'échouée',
    interrompue: 'interrompue',
    enCours: 'en cours',
  } as const;
  const STATUT = {
    installee: 'installée',
    dejaAJour: 'plus proposée par Windows (déjà installée ou remplacée)',
    echec: 'échec',
    annulee: 'annulée',
  } as const;

  async function chercherWindows() {
    rechercheWindows = true;
    erreurWindows = '';
    bilanWindows = null;
    try {
      const trouvees = await chercherLesMisesAJourWindows();
      windows = trouvees;
      cochees = Object.fromEntries(trouvees.map((m) => [m.cle, m.parDefaut]));
    } catch (e) {
      erreurWindows = messageErreur(e);
    } finally {
      rechercheWindows = false;
    }
  }

  async function installerWindows() {
    confirmerWindows = false;
    installationWindows = true;
    erreurWindows = '';
    try {
      bilanWindows = await installerLesMisesAJourWindows(aInstaller.map((m) => m.cle));
    } catch (e) {
      erreurWindows = messageErreur(e);
    } finally {
      installationWindows = false;
    }
    // Ce qui reste se relit : la liste ne doit pas proposer ce qui vient de s'installer.
    if (bilanWindows !== null) {
      const bilan = bilanWindows;
      await chercherWindows();
      bilanWindows = bilan;
    }
  }

  async function voirLHistorique() {
    chargementHistorique = true;
    erreurWindows = '';
    try {
      historique = await historiqueDeWindowsUpdate();
    } catch (e) {
      erreurWindows = messageErreur(e);
    } finally {
      chargementHistorique = false;
    }
  }

  // Applications : la liste cherchée par winget, ce qui est coché, les notes lues à la demande, le bilan.
  let applis = $state<RechercheApplis | null>(null);
  let appliCochee = $state<Record<string, boolean>>({});
  let rechercheApplis = $state(false);
  let installationApplis = $state(false);
  let confirmerApplis = $state(false);
  let bilanApplis = $state<BilanApplis | null>(null);
  let erreurApplis = $state('');
  let notes = $state<Record<string, NotesAppli>>({});

  const applisAInstaller = $derived((applis?.paquets ?? []).filter((p) => appliCochee[p.id] === true));
  const STATUT_APPLI = {
    installee: 'mise à jour',
    dejaAJour: 'déjà à jour',
    echec: 'échec',
    annulee: 'annulée',
  } as const;

  async function chercherApplis() {
    rechercheApplis = true;
    erreurApplis = '';
    bilanApplis = null;
    try {
      const trouvees = await chercherLesMisesAJourApplis();
      applis = trouvees;
      appliCochee = Object.fromEntries(trouvees.paquets.map((p) => [p.id, p.parDefaut]));
      notes = {};
    } catch (e) {
      erreurApplis = messageErreur(e);
    } finally {
      rechercheApplis = false;
    }
  }

  async function voirLesNotes(id: string, source: string | null) {
    try {
      notes[id] = await notesDeVersionDUneAppli(id, source);
    } catch (e) {
      erreurApplis = messageErreur(e);
    }
  }

  async function installerApplis() {
    confirmerApplis = false;
    installationApplis = true;
    erreurApplis = '';
    try {
      bilanApplis = await installerLesMisesAJourApplis(applisAInstaller.map((p) => p.id));
    } catch (e) {
      erreurApplis = messageErreur(e);
    } finally {
      installationApplis = false;
    }
    if (bilanApplis !== null) {
      const bilan = bilanApplis;
      await chercherApplis();
      bilanApplis = bilan;
    }
  }

  async function verifierLePilote() {
    enCours = true;
    erreur = '';
    try {
      pilote = await verifierLePiloteNvidia();
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      enCours = false;
    }
  }

  async function ouvrir(adresse: string) {
    retour = '';
    try {
      await ouvrirLien(adresse);
    } catch (e) {
      retour = messageErreur(e);
    }
  }

  $effect(() => {
    void situerLeBios()
      .then((b) => (bios = b))
      .catch((e: unknown) => (erreur = messageErreur(e)));
  });
</script>

<h1>Mises à jour</h1>
<p class="sous-titre">Le pilote de ta carte et le BIOS. Rien ne part vers Internet avant que tu le demandes.</p>

{#if erreur}<ASavoir titre="Indisponible">{erreur}</ASavoir>{/if}

<Panneau titre="Pilote NVIDIA" accentue>
  {#if pilote === undefined}
    <p class="discret">
      Compare ton pilote au dernier Game Ready publié par NVIDIA. Une connexion vers le site de NVIDIA (et vers GitHub pour la
      table des modèles) est faite à ta demande.
    </p>
  {:else if pilote === null}
    <p>Aucune carte NVIDIA sur ce PC.</p>
  {:else}
    <p>
      <strong>{pilote.carte}</strong> · pilote installé : <strong>{pilote.installe ?? 'illisible'}</strong>
    </p>
    {#if pilote.dernier}
      <p role="status">
        Dernier Game Ready : <strong>{pilote.dernier.version}</strong>{pilote.dernier.date ? ` du ${pilote.dernier.date}` : ''}{pilote.dernier.taille
          ? ` · ${pilote.dernier.taille}`
          : ''}.
        {#if pilote.plusRecent}
          <span class="cyan">Une version plus récente existe.</span>
        {:else}
          Ton pilote est à jour.
        {/if}
      </p>
      <div class="actions">
        {#if pilote.dernier.details}
          <Bouton petit genre="discret" onclick={() => void ouvrir(pilote?.dernier?.details ?? '')}>Notes de version</Bouton>
        {/if}
        {#if pilote.plusRecent && pilote.dernier.telechargement}
          <Bouton petit onclick={() => void ouvrir(pilote?.dernier?.telechargement ?? '')}>Télécharger</Bouton>
        {/if}
      </div>
    {:else if pilote.erreur}
      <p class="refus" role="alert">{pilote.erreur}</p>
    {/if}
    {#if pilote.plusRecent}
      <p class="discret">
        Un nouveau pilote peut changer la stabilité d'un réglage : après l'avoir installé, refais l'assistant GPU (Équilibre).
      </p>
    {/if}
  {/if}
  <div class="actions">
    <Bouton desactive={enCours} onclick={() => void verifierLePilote()}>
      {enCours ? 'Vérification…' : pilote === undefined ? 'Vérifier le pilote' : 'Vérifier de nouveau'}
    </Bouton>
  </div>
</Panneau>

<Panneau titre="Windows Update">
  {#if windows === null}
    <p class="discret">
      Cherche ce que Windows Update propose, par l'interface officielle de Windows. La recherche part vers les serveurs de
      Microsoft (de 10 à 60 secondes) ; rien n'est installé sans ton accord.
    </p>
  {:else if windows.length === 0}
    <p role="status">Rien à installer : Windows est à jour.</p>
  {:else}
    <ul>
      {#each windows as m (m.cle)}
        <li>
          <label class="case">
            <input type="checkbox" bind:checked={cochees[m.cle]} disabled={installationWindows} />
            <span class="nom">
              <strong>{m.titre}</strong>
              <span class="taille">{m.octets > 0 && m.octets < Number.MAX_SAFE_INTEGER ? octetsLisibles(m.octets) : ''}</span>
              {#if m.drapeaux.securite}<span class="marque cyan">sécurité</span>{/if}
              {#if m.drapeaux.redemarrage}<span class="marque">redémarrage</span>{/if}
              {#if m.drapeaux.pilote}<span class="marque orange">pilote</span>{/if}
              {#if m.drapeaux.majeure}<span class="marque orange">nouvelle version de Windows</span>{/if}
              {#if m.drapeaux.facultative}<span class="marque orange">facultative</span>{/if}
              <small>{m.raison}</small>
              {#if m.details}<small>{m.details}</small>{/if}
              {#if m.failles.length > 0}
                <small>Corrige {m.failles.length} faille{m.failles.length > 1 ? 's' : ''} de sécurité (CVE).</small>
              {/if}
            </span>
          </label>
          {#if m.lien}
            <Bouton petit genre="discret" onclick={() => void ouvrir(m.lien ?? '')}>Plus d'infos</Bouton>
          {/if}
        </li>
      {/each}
    </ul>
    <div class="actions">
      <span class="discret">
        {aInstaller.length} sélectionnée{aInstaller.length > 1 ? 's' : ''}{tailleChoisie > 0 && tailleChoisie < Number.MAX_SAFE_INTEGER
          ? ` · ${octetsLisibles(tailleChoisie)}`
          : ''}{aRedemarrer ? ' · redémarrage attendu' : ''}
      </span>
      <Bouton
        genre="principal"
        desactive={installationWindows || rechercheWindows || aInstaller.length === 0}
        onclick={() => (confirmerWindows = true)}
      >
        {installationWindows ? 'Installation en cours…' : `Installer la sélection (${aInstaller.length})`}
      </Bouton>
    </div>
  {/if}
  {#if erreurWindows}<p class="refus" role="alert">{erreurWindows}</p>{/if}
  <div class="actions">
    <Bouton genre="discret" desactive={chargementHistorique} onclick={() => void voirLHistorique()}>
      {chargementHistorique ? 'Lecture…' : 'Voir l’historique'}
    </Bouton>
    <Bouton desactive={rechercheWindows || installationWindows} onclick={() => void chercherWindows()}>
      {rechercheWindows ? 'Recherche en cours…' : windows === null ? 'Chercher les mises à jour' : 'Chercher de nouveau'}
    </Bouton>
  </div>
</Panneau>

<Panneau titre="Applications (winget)">
  {#if applis === null}
    <p class="discret">
      Cherche les applications qui ont une nouvelle version, par winget, le gestionnaire de paquets officiel de Windows. Rien
      n'est installé sans ton accord ; une application ouverte doit être fermée avant sa mise à jour.
    </p>
  {:else if applis.paquets.length === 0}
    <p role="status">Rien à mettre à jour : tes applications sont à jour.</p>
  {:else}
    <ul>
      {#each applis.paquets as p (p.id)}
        <li>
          <label class="case">
            <input type="checkbox" bind:checked={appliCochee[p.id]} disabled={installationApplis} />
            <span class="nom">
              <strong>{p.nom}</strong>
              <span class="taille">{p.installee ?? 'version inconnue'} → {p.disponible}</span>
              {#if p.inconnue}<span class="marque orange">version inconnue</span>{/if}
              <small>{p.raison}</small>
              {#if notes[p.id]}
                <small class="notes">{notes[p.id]?.texte ?? 'Pas de notes de version dans ce paquet.'}</small>
                {#if notes[p.id]?.adresse}<small>{notes[p.id]?.adresse}</small>{/if}
              {/if}
            </span>
          </label>
          <Bouton petit genre="discret" desactive={installationApplis} onclick={() => void voirLesNotes(p.id, p.source)}>
            Notes de version
          </Bouton>
        </li>
      {/each}
    </ul>
    <div class="actions">
      <span class="discret">{applisAInstaller.length} sélectionnée{applisAInstaller.length > 1 ? 's' : ''}</span>
      <Bouton
        genre="principal"
        desactive={installationApplis || rechercheApplis || applisAInstaller.length === 0}
        onclick={() => (confirmerApplis = true)}
      >
        {installationApplis ? 'Mise à jour en cours…' : `Mettre à jour la sélection (${applisAInstaller.length})`}
      </Bouton>
    </div>
  {/if}
  {#if applis && applis.ignores.length > 0}
    <p class="discret">Non proposées :</p>
    <ul>
      {#each applis.ignores as i, rang (rang)}
        <li><span class="nom">{i.nom}<small>{i.raison}</small></span></li>
      {/each}
    </ul>
  {/if}
  {#if erreurApplis}<p class="refus" role="alert">{erreurApplis}</p>{/if}
  <div class="actions">
    <Bouton desactive={rechercheApplis || installationApplis} onclick={() => void chercherApplis()}>
      {rechercheApplis ? 'Recherche en cours…' : applis === null ? 'Chercher les mises à jour' : 'Chercher de nouveau'}
    </Bouton>
  </div>
</Panneau>

{#if bilanApplis}
  <Panneau titre="Mises à jour d'applications terminées" accentue>
    <p class="discret">{bilanApplis.pointCree ? 'Point de restauration créé : ' : 'Point de restauration non créé : '}{bilanApplis.pointDeRestauration}</p>
    <ul>
      {#each bilanApplis.resultats as r (r.id)}
        <li>
          <span class="nom">
            <strong>{r.nom}</strong>
            <small>{STATUT_APPLI[r.statut]}</small>
            {#if r.erreur}<small class="refus">{r.erreur}</small>{/if}
          </span>
        </li>
      {/each}
    </ul>
    {#if bilanApplis.redemarrage}<p role="status"><strong>Un redémarrage est nécessaire</strong> pour finir.</p>{/if}
  </Panneau>
{/if}

{#if confirmerApplis}
  <Dialogue titre="Mettre ces applications à jour ?" fermer={() => (confirmerApplis = false)}>
    <ul>
      {#each applisAInstaller as p (p.id)}
        <li>
          <span class="nom">{p.nom}</span>
          <span class="valeurs">{p.installee ?? '?'} → {p.disponible}</span>
        </li>
      {/each}
    </ul>
    <p>
      Un point de restauration Windows est créé d'abord. Les mises à jour se font en silence, une à la fois, par winget. Une
      application ouverte peut refuser : ferme-la d'abord, ou réessaie après.
    </p>
    {#if applisAInstaller.some((p) => p.inconnue)}
      <p>Pour une application dont la version est inconnue, la mise à jour peut réinstaller la même version.</p>
    {/if}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmerApplis = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void installerApplis()}>Mettre à jour</Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if bilanWindows}
  <Panneau titre="Installation terminée" accentue>
    <p class="discret">{bilanWindows.pointCree ? 'Point de restauration créé : ' : 'Point de restauration non créé : '}{bilanWindows.pointDeRestauration}</p>
    <ul>
      {#each bilanWindows.resultats as r (r.cle)}
        <li>
          <span class="nom">
            <strong>{r.titre}</strong>
            <small>{STATUT[r.statut]}</small>
            {#if r.erreur}<small class="refus">{r.erreur}</small>{/if}
          </span>
        </li>
      {/each}
    </ul>
    {#if bilanWindows.redemarrage}
      <p role="status"><strong>Un redémarrage est nécessaire</strong> pour finir l'installation.</p>
    {/if}
  </Panneau>
{/if}

{#if historique}
  <Panneau titre="Historique de Windows Update">
    {#if historique.operations.length === 0}
      <p class="discret">Aucune opération notée.</p>
    {:else}
      <ul>
        {#each historique.operations as o, rang (rang)}
          <li>
            <span class="nom">
              <strong>{o.desinstallation ? 'Désinstallation · ' : ''}{o.titre}</strong>
              <small>{o.quand} · {ISSUE[o.issue]}{o.parAria ? ' · depuis Aria Cockpit' : ''}</small>
            </span>
            {#if o.lien}
              <Bouton petit genre="discret" onclick={() => void ouvrir(o.lien ?? '')}>Plus d'infos</Bouton>
            {/if}
          </li>
        {/each}
      </ul>
      {#if historique.definitionsRegroupees > 0}
        <p class="discret">
          {historique.definitionsRegroupees} mise{historique.definitionsRegroupees > 1 ? 's' : ''} à jour des définitions de
          Defender masquée{historique.definitionsRegroupees > 1 ? 's' : ''} : elles arrivent plusieurs fois par jour.
        </p>
      {/if}
    {/if}
  </Panneau>
{/if}

{#if confirmerWindows}
  <Dialogue titre="Installer ces mises à jour ?" fermer={() => (confirmerWindows = false)}>
    <ul>
      {#each aInstaller as m (m.cle)}
        <li>
          <span class="nom">{m.titre}</span>
          <span class="valeurs">{m.octets > 0 && m.octets < Number.MAX_SAFE_INTEGER ? octetsLisibles(m.octets) : ''}</span>
        </li>
      {/each}
    </ul>
    <p>
      Un point de restauration Windows est créé d'abord. Une mise à jour ne se désinstalle pas depuis Aria Cockpit : le point
      de restauration est ton filet de sécurité.
    </p>
    {#if aRedemarrer}<p>Un redémarrage sera nécessaire pour finir l'installation.</p>{/if}
    {#each risques as m (m.cle)}
      <p><strong>{m.titre} :</strong> {m.raison}</p>
    {/each}
    {#snippet pied()}
      <Bouton genre="discret" onclick={() => (confirmerWindows = false)}>Annuler</Bouton>
      <Bouton genre="principal" onclick={() => void installerWindows()}>Installer</Bouton>
    {/snippet}
  </Dialogue>
{/if}

{#if bios}
  <Panneau titre="BIOS">
    <p><strong>{bios.version}</strong></p>
    <p class="discret">{bios.detail}</p>
    <div class="actions">
      <Bouton genre="secondaire" onclick={() => void ouvrir(bios?.recherche ?? '')}>Chercher une mise à jour du BIOS</Bouton>
    </div>
    <p class="discret">Le BIOS ne se met jamais à jour depuis Aria Cockpit : c'est toi, avec l'outil du fabricant.</p>
  </Panneau>
{/if}

{#if retour}<p class="refus" role="alert">{retour}</p>{/if}

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 14px;
    margin-top: 12px;
  }

  .cyan {
    color: var(--cyan);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
    border-bottom: 1px solid var(--ligne);
  }

  .case {
    display: flex;
    flex: 1;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
  }

  .nom {
    flex: 1;
    min-width: 0;
  }

  small {
    display: block;
    color: var(--texte-2);
    font-size: 12px;
  }

  small.refus {
    color: var(--rouge);
  }

  .taille,
  .valeurs {
    margin-left: 8px;
    font: 400 12px var(--police-code);
  }

  .marque {
    margin-left: 8px;
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--texte-2);
  }

  .marque.cyan {
    color: var(--cyan);
  }

  .marque.orange {
    color: var(--orange);
  }

  .actions > span {
    flex: 1;
  }

  small.notes {
    white-space: pre-line;
  }

  .refus {
    color: var(--rouge);
  }
</style>
