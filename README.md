<p align="center">
  <img src="docs/logo.png" width="160"
       alt="Logo d'Aria Cockpit : le A de la famille Aria dans sa cartouche, avec trois curseurs">
</p>

<h1 align="center">Aria Cockpit</h1>

<p align="center">
  <strong>Le tableau de bord de ton PC de jeu : il analyse le matériel, surveille la carte graphique et propose les bons
  réglages Windows et NVIDIA.</strong>
</p>

<p align="center">
  <a href="https://github.com/ZedjeK/Aria-Cockpit/releases/latest">
    <img src="https://img.shields.io/github/v/release/ZedjeK/Aria-Cockpit?label=version&color=f28c28" alt="Dernière version">
  </a>
  <img src="https://img.shields.io/badge/Windows-11%20x64-0078d4" alt="Windows 11, 64 bits">
  <img src="https://img.shields.io/badge/t%C3%A9l%C3%A9m%C3%A9trie-aucune-2ea44f" alt="Aucune télémétrie">
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/ZedjeK/Aria-Cockpit?label=licence&color=5b7cfa" alt="Licence MIT">
  </a>
</p>

<p align="center">
  <a href="https://github.com/ZedjeK/Aria-Cockpit/releases/latest"><strong>Télécharger la dernière version</strong></a>
  · <a href="#installation">Installation</a>
  · <a href="#limites-à-connaître">Limites à connaître</a>
</p>

<p align="center">
  <img src="docs/capture.png" width="900"
    alt="Aria Cockpit, page Mon PC : la fiche du matériel détecté et la carte graphique suivie en direct">
</p>

## Ce qu'il fait

Aria Cockpit analyse ton PC, surveille ta carte graphique en direct et te propose les bons réglages Windows, NVIDIA et
de confidentialité, jusqu'à l'undervolt guidé par un assistant. Rien n'est modifié sans ton accord, et tout se restaure.

- **Mon PC** : la fiche du matériel détecté, la carte NVIDIA en direct (température, charge, mémoire vidéo, fréquence,
  consommation, ventilateur), une jauge de conformité et l'export de la fiche en HTML.
- **Diagnostic** : les vérifications du matériel, du pilote et de Windows, avec le guide BIOS de ta marque de carte
  mère et un bouton pour redémarrer droit sur le BIOS.
- **Optimisation** : un onglet par catégorie (Windows, batterie des portables Dell et HP, NVIDIA, confidentialité,
  démarrage, applications préinstallées). Valeur actuelle → valeur proposée, cases à cocher, puis résultat.
- **Réglage GPU** : cinq onglets. L'assistant guidé (Équilibre, Économie, Performance), les curseurs, tes profils, le
  garde-fou qui relève les plantages du pilote, et la courbe de ventilation.
- **Mises à jour** : le pilote NVIDIA comparé au dernier Game Ready, le BIOS, Windows Update et les applications
  (winget). Rien ne part vers Internet avant un clic.
- **Nettoyage** : huit éléments, avec l'espace récupérable de chacun, supprimés après confirmation.
- **Espace disque** : ce qui prend la place sur tes disques, en carte, en anneau et dossier par dossier, avec les plus
  gros fichiers, leurs types, leur âge et une recherche. L'analyse est en lecture seule.
  À partir de la version qui suivra la 0.33.1, elle trouve aussi les doublons, et ce que tu coches peut partir à la
  corbeille de Windows, après ton accord.
- **Restauration** : le choix d'une sauvegarde, puis le retour aux valeurs enregistrées (lui-même annulable).
- **Journal** : ce que l'appli a fait, dans l'ordre, et l'export du diagnostic pour signaler un problème.
- **Paramètres** : ce qui règle Aria Cockpit elle-même : démarrage avec Windows, recherche de mise à jour,
  désinstallation.

**Rien n'est modifié sans ton accord.** Chaque changement est récapitulé avant d'être appliqué. Pour les réglages de
Windows, de NVIDIA, de confidentialité et de démarrage, Aria Cockpit sauvegarde d'abord les valeurs d'origine et crée un
point de restauration Windows : la page Restauration les remet.

Ce qu'il ne fait pas, par choix : régler une carte jeu par jeu ou mesurer des FPS dans ton jeu, mettre à jour le BIOS
(le seul réglage qu'il y écrit est la limite de charge de la batterie des portables Dell et HP), déverrouiller la
tension ou la puissance de la carte, et mesurer le ray tracing ou le DLSS dans son banc d'essai.

## Avant de commencer

- **Windows 11, en 64 bits.** Sur un PC ARM, l'exe peut tourner par l'émulation de Windows, sans garantie.
- **WebView2**, le moteur d'affichage de Windows, déjà présent sur Windows 11 (s'il manque, voir « Si ça ne marche
  pas »). Rien d'autre à installer.
- **Un compte administrateur de Windows.** La fenêtre s'ouvre sans les droits. Windows te demande ton accord à la
  première action qui en a besoin (registre de la machine, services, carte graphique, ventilateurs, mises à jour,
  nettoyage de Windows…), puis plus jusqu'à la fermeture de l'appli. Tes réglages de compte (souris, Mode Jeu…) sont
  écrits dans ton compte, même si un autre administrateur donne l'accord.
- **Une carte NVIDIA** pour le Réglage GPU, le banc d'essai, la ventilation et la lecture en direct de la carte. Les
  autres pages servent sur tout PC.

## Installation

1. Télécharge `Aria-Cockpit-<version>.zip` depuis la page des [versions](https://github.com/ZedjeK/Aria-Cockpit/releases).
   Il contient un dossier `Aria-Cockpit-<version>` avec `Aria-Cockpit.exe`, `LICENCES-TIERS.txt`, `BUILDINFO.txt` et
   `fichiers.txt`, la liste de ce que l'installation copie.
2. Décompresse d'abord le zip en entier : clic droit, « Extraire tout ». Lancé depuis l'aperçu du zip dans
   l'Explorateur, l'exe ne s'installe pas : il te demande de décompresser d'abord.
3. Lance `Aria-Cockpit.exe` depuis le dossier obtenu. L'appli propose de s'installer avant de s'ouvrir, et Windows
   demande ton accord pour l'installation :
   - **Installer** range l'exe et les fichiers de `fichiers.txt` dans `C:\Program Files\Aria-Cockpit`, garde la version
     déjà installée, s'il y en a une, dans le sous-dossier `versions`, puis relance l'appli depuis là. La case « Créer
     un raccourci sur le Bureau », décochée d'office, ajoute un raccourci sur ton Bureau seulement ; un raccourci du
     même nom qui pointe vers un autre programme reste tel quel.
   - **Annuler** ferme l'appli sans rien installer.

   Le dossier décompressé ne sert plus ensuite : tu peux le supprimer.

Il n'y a pas d'usage sans installation : un exe lancé hors de son dossier propose toujours de s'installer.

Pourquoi `Program Files` : ce qui exige les droits administrateur est fait par le même exe, et seuls les
administrateurs modifient ce dossier. Un programme lancé sans droits ne peut donc pas y remplacer l'exe. Avant de
copier, l'appli vérifie les droits du dossier, et elle refuse de travailler avec les droits s'il est plus ouvert.

Si Windows ou ton antivirus bloque l'exe, voir « Si ça ne marche pas ».

## Si ça ne marche pas

- **« WebView2 n'est pas installé »** : WebView2 est le moteur d'affichage de Windows qui dessine la fenêtre de l'appli.
  Il manque rarement sur Windows 11. L'appli propose d'ouvrir la page de Microsoft : installe « Microsoft Edge WebView2
  Runtime », puis relance l'appli. La page :
  https://developer.microsoft.com/microsoft-edge/webview2/consumer/
- **« Windows a protégé votre ordinateur »** (SmartScreen) : l'exe n'est pas signé, et Windows se méfie d'un exe qu'il
  voit peu. Clique sur « Informations complémentaires », puis sur « Exécuter quand même ». Le code source complet est
  dans ce dépôt.
- **Le contrôle intelligent des applications bloque l'exe** : sur un PC où il est actif, Windows refuse un exe non
  signé, sans exception possible pour une seule appli. Tant qu'elle n'est pas signée, l'appli ne peut pas s'y lancer.
  Voir [Limites à connaître](#limites-à-connaître).
- **L'antivirus met l'exe en quarantaine** : un exe récent et non signé est parfois pris pour suspect. Vérifie d'abord
  qu'il vient de la page des versions de ce dépôt : l'empreinte du zip (`Get-FileHash`) doit être celle du fichier
  `.sha256` publié avec la version, et `gh attestation verify Aria-Cockpit-<version>.zip --repo ZedjeK/Aria-Cockpit`
  confirme sa provenance. Restaure-le ensuite depuis la quarantaine, et signale le faux positif à l'éditeur de ton
  antivirus.
- **« Aria Cockpit doit d'abord être décompressé »** : l'exe a été lancé depuis l'aperçu du zip, et l'Explorateur n'en a
  extrait que l'exe, sans les fichiers livrés à côté de lui. Ferme le message, décompresse le zip en entier (clic droit,
  « Extraire tout »), puis lance l'exe du dossier obtenu.

Pour signaler un problème : dans l'appli, page « Journal », bouton « Exporter le diagnostic ». Le texte copié (version,
Windows, réglages, dernières lignes du journal) ne contient aucun secret, et le chemin de ton profil Windows y devient
`%USERPROFILE%`. Relis-le avant de le coller dans le formulaire de bug du dépôt : le journal ne nomme pas tes
fichiers, mais un réglage ou un message d'erreur peut en citer un. L'appli n'envoie rien elle-même.

## Premiers pas

Au premier lancement, un assistant présente l'appli et règle l'essentiel : la recherche d'une nouvelle version au
lancement, le démarrage avec Windows et le fond animé. Si tu viens de la 0.30, il dit aussi ce qu'il a repris de tes
données (voir « Mises à jour »). Il se rouvre depuis les Paramètres.

Ensuite, dans l'ordre :

1. **Mon PC** lit ton matériel dès son ouverture, en quelques secondes.
2. **Diagnostic** classe ce qui est à corriger, ce qui est pour info et ce qui est conforme.
3. **Optimisation** propose les réglages : coche, clique sur « Appliquer », confirme. Chaque réglage se remet depuis
   **Restauration**.
4. **Réglage GPU**, si tu as une carte NVIDIA : l'assistant Équilibre cherche le même niveau de FPS avec moins de watts,
   en une quarantaine de minutes sur une RTX 4080 SUPER.

**Pendant une analyse ou une autre opération**, l'appli s'assombrit derrière une carte qui dit ce qui se fait, depuis
combien de temps, et où elle en est quand elle le sait. Une opération de moins d'une seconde ne montre rien. La fenêtre
se réduit et se déplace toujours ; la croix la range dans son icône, et l'opération continue.

- **« Continuer en arrière-plan »**, ou Échap, rend l'appli sans rien arrêter.
- **« Annuler »** n'apparaît que là où l'opération sait s'arrêter en route : les analyses et les recherches de la page
  Espace disque, le nettoyage, l'installation des mises à jour, le test du banc d'essai.
- **Un échec** reste affiché en rouge, avec sa raison, jusqu'à « Fermer ».
- L'assistant du Réglage GPU garde son propre écran.

## Mon PC et Diagnostic

**Mon PC** montre une rubrique par composant : processeur, carte graphique, mémoire, carte mère, stockage, écrans,
réseau, système, et la batterie sur un portable. La carte NVIDIA est reconnue grâce à une table de 96 modèles GeForce,
de la GTX 750 (Maxwell) aux RTX 50 (Blackwell), bureau et portable (`config/gpus/geforce.json`) : architecture, type de
mémoire (GDDR5 à GDDR7) et niveau de DLSS s'affichent dans la fiche. Fréquences et puissances ne sont pas dans la
table : elles varient d'un fabricant à l'autre et sont lues en direct sur la carte.

Le panneau « Carte graphique en direct » vient de NVML (`nvml.dll`, installée avec le pilote NVIDIA,
[documentation officielle](https://docs.nvidia.com/deploy/nvml-api/)), en lecture seule : une lecture par seconde.
La jauge « Conformité » compte les vérifications conformes du Diagnostic.

**Exporter en HTML** écrit la fiche du PC (matériel, périphériques, diagnostic, accès au BIOS) dans un seul fichier
autonome, rangé dans `Rapports` et ouvert dans ton navigateur. Le thème est néon à l'écran, et clair à l'impression ou
en PDF. La case « Masquer les infos personnelles », cochée par défaut, remplace le nom du PC et celui de l'utilisateur,
y compris dans les chemins.

**Diagnostic** (lecture seule) passe en revue : le branchement des écrans (carte graphique ou carte mère), le câble, la
fréquence et le HDR ; le lien PCIe et le Resizable BAR de la carte NVIDIA ; la mémoire (canaux, vitesse, profil
XMP/EXPO) ; le microcode Intel de 13e et 14e génération ; le mode de démarrage, Secure Boot, le TPM, l'intégrité de la
mémoire, le SMT et la virtualisation ; l'âge du BIOS (au-delà de 2 ans) et du pilote graphique ; la santé, l'usure et
l'espace libre des disques, et les jeux installés sur un disque dur ; le réseau ; le pare-feu Windows (profils domaine,
privé et public) ; la date du dernier correctif Windows (alerte au-delà de 45 jours) ; la protection du système et le
redémarrage en attente ; les programmes au démarrage (désactivables et toujours gardés comptés à part, conseil à partir
de 5 désactivables) ; G-SYNC (disponible mais désactivé) ; le conseil DLSS au modèle près ; la limite de puissance de la
carte comparée à sa valeur d'usine (une carte bridée par NVIDIA App ou Afterburner est signalée) ; et, sur un portable,
la santé de la batterie et sa limite de charge.

Les corrections qui se font dans le BIOS sont expliquées pas à pas pour ASUS, MSI, Gigabyte et ASRock (plus un guide
générique). Le bouton « Redémarrer dans le BIOS », proposé après confirmation quand Windows démarre en UEFI, redémarre
le PC dans 10 secondes, droit sur le BIOS.

## Optimisation

Un sous-onglet par catégorie, toujours dans le même ordre : Windows, Batterie, NVIDIA, Confidentialité, Démarrage,
Applis. « Batterie » et « NVIDIA » n'apparaissent que si ce PC a de quoi les remplir. Chaque ligne dit la valeur
actuelle → la valeur proposée, avec la raison. Avant d'appliquer, une confirmation récapitule les changements ; Aria
Cockpit sauvegarde alors les valeurs actuelles et crée un point de restauration Windows. La page Restauration présente
les réglages d'une sauvegarde de la même façon.

### Batterie (portables)

Une batterie lithium-ion qui reste chargée à 100 %, surtout au chaud, perd sa capacité bien plus vite : c'est le cas
d'un portable de jeu branché en permanence. Windows n'a pas d'interface commune pour limiter la charge, chaque fabricant
a la sienne. Aria Cockpit règle la limite sur les portables dont le BIOS Dell ou HP l'expose :

- **Dell** (et Alienware si le BIOS l'expose) : mode personnalisé, avec arrêt de la charge à 80 % et reprise sous 50 %.
- **HP** : le mode « Battery Health Manager » du BIOS qui plafonne la charge.

Dans les deux cas, Aria Cockpit passe par l'interface WMI du BIOS et écrit le réglage dans le BIOS. Le réglage reste
après un redémarrage, et se défait ici ou depuis Restauration. Avec un mot de passe du BIOS (F2 chez Dell, F10 chez HP),
il n'est pas proposé : le diagnostic dit de le régler dans le BIOS.

Pour les autres marques, Aria Cockpit n'écrit rien : le diagnostic dit où régler la limite. ASUS : MyASUS ou Armoury
Crate, « Battery Health Charging ». Lenovo : Lenovo Vantage (seuils personnalisés sur un ThinkPad, mode conservation
ailleurs). Acer : Acer Care Center, AcerSense ou NitroSense, « Battery Charge Limit ». MSI : MSI Center, « Battery
Master ». Surface : l'application Surface. Sinon : le logiciel du fabricant ou le BIOS.

### Windows

Fréquence maximale de chaque écran, plan d'alimentation adapté (Performances élevées avec état minimal du processeur à
20 % sur un PC fixe ; sur un portable, le plan est conservé et le mode d'alimentation sur secteur passe en Performances
optimales), Mode Jeu, planification GPU accélérée, optimisations des jeux en mode fenêtré, taux de rafraîchissement
variable, enregistrement en arrière-plan de la Xbox Game Bar, accélération de la souris et, en option de confort,
animations de Windows.

**Veille prolongée et démarrage rapide** (PC fixe, décoché) : activée, la veille prolongée réserve sur le disque système
un fichier `hiberfil.sys` de la taille d'une bonne part de la mémoire (25 Go sur un PC à 64 Go). La couper
(`powercfg /hibernate off`, l'outil officiel) rend cette place, affichée dans la raison du réglage. Le démarrage rapide,
qui s'appuie sur elle, est coupé avec : « Arrêter » éteint alors vraiment Windows, et le PC démarre à froid, quelques
secondes de plus. La veille simple reste disponible. Restaurer le réglage réactive la veille prolongée et recrée le
fichier. Jamais proposé sur un portable, où la veille prolongée sauve le travail en cours quand la batterie se vide.

**Pilotes livrés par Windows Update** (décoché) : stratégie officielle « Ne pas inclure les pilotes avec les mises à
jour Windows » (`ExcludeWUDriversInQualityUpdate`). Windows Update ne remplace plus tes pilotes de lui-même, dont celui
de la carte graphique : un pilote changé sans toi peut défaire un réglage GPU validé. Contrepartie : les autres pilotes
(réseau, audio, chipset…) ne sont plus mis à jour par Windows Update non plus, c'est à toi de les suivre.

### NVIDIA

Aria Cockpit parle au pilote via NVAPI (`nvapi64.dll`, installée avec le pilote), avec les seuls identifiants publiés
par NVIDIA dans le [SDK NVAPI](https://github.com/NVIDIA/nvapi) (licence MIT). Les réglages modifiés sont ceux du profil
global (« Paramètres globaux » de l'application NVIDIA) ; les profils propres à chaque jeu restent prioritaires.

| Réglage | Proposé | Condition |
|---|---|---|
| G-SYNC | Plein écran seulement, **s'il est désactivé** (voir plus bas) | écran NVIDIA compatible ; décoché d'office |
| Mode faible latence | Une image en attente (voir plus bas) | toujours |
| Synchronisation verticale | Activée par le pilote | G-SYNC actif sur l'écran principal |
| Nombre d'images par seconde maximal | Fréquence max − 3 (ex. 141 à 144 Hz) | G-SYNC actif sur l'écran principal |
| Fréquence préférée | La plus élevée disponible | toujours |
| Taille du cache des shaders | Illimité | toujours |
| Gestion de l'alimentation | Retour à « Normal » | seulement si « Performances maximales » |
| Processeur graphique préféré | Processeur NVIDIA (décoché, autonomie réduite) | portable à deux puces graphiques |
| Plage dynamique (par écran) | Complète (0-255) | écran NVIDIA en plage limitée, RGB, sans HDR |

Un réglage jamais modifié s'affiche « (par défaut) » ; le restaurer remet la valeur d'usine du pilote. L'application
NVIDIA peut continuer d'afficher « Désactivé » pour son mode de faible latence : Aria règle le nombre d'images en
attente, pas cet interrupteur. Le réglage « G-SYNC » est celui que NVIDIA publie dans son SDK (`VRR_MODE`, « Enable
G-SYNC globally » : désactivé, plein écran seulement, plein écran et fenêtré). Il vaut pour G-SYNC et pour G-SYNC
Compatible (FreeSync). Il rallume un G-SYNC coupé dans le pilote ; un G-SYNC déjà actif est laissé tel quel. Il est
décoché d'office, car couper G-SYNC est parfois voulu (fréquence fixe pour le jeu compétitif). Une fois G-SYNC rallumé,
il faut relire la page : la synchronisation verticale et la limite d'images ne sont proposées que sur un écran G-SYNC
actif. Si le réglage est déjà sur un mode actif et que G-SYNC reste éteint, c'est l'application NVIDIA (Système →
Écrans) qui le coupe : le diagnostic l'indique. Ferme l'application NVIDIA avant d'appliquer : un clic sur « Appliquer »
de sa part pourrait remettre ses anciennes valeurs.

### Confidentialité

Réglages officiels (Policy CSP Microsoft, valables sur Windows 11 Pro) ou options écrites par les Paramètres eux-mêmes.
Trois réglages (écrans de configuration, rappels de compte, installation automatique d'applications) écrivent des
options que Microsoft ne documente pas : leurs noms viennent de guides de la communauté, et leur effet n'a pas été
mesuré par Aria. Couper des services n'apporte aucun gain de performances mesurable : l'intérêt est la vie privée et la
réduction de la surface d'attaque.

- **Cochés** :
  - données de diagnostic au minimum (niveau « Obligatoire » ; le niveau zéro est réservé à Entreprise et Éducation) ;
  - demandes de commentaires, expériences personnalisées, identifiant de publicité, historique d'activité ;
  - recherche Bing du menu Démarrer (effet secondaire : plus de recherches récentes dans l'Explorateur) ;
  - mises en avant de la recherche (illustrations et contenus du jour), et recherche dans tes contenus en ligne
    (OneDrive, SharePoint…) : à laisser telle quelle si tu retrouves tes fichiers en ligne par le menu Démarrer ;
  - envoi à Microsoft de ce que tu tapes ou écris à la main (« Améliorer l'écriture manuscrite et la saisie ») ;
  - assistance à distance : plus d'invitation permettant à quelqu'un de voir ou de piloter le PC ; tant que le
    réglage est en place, la case des Propriétés système ne se change plus à la main ;
  - recommandations du menu Démarrer, suggestions et astuces (Paramètres, écran de verrouillage) ;
  - écrans « Terminons la configuration de votre appareil » et de bienvenue, qui reviennent après une mise à jour ;
  - rappels de compte Microsoft dans le menu Démarrer et bandeaux du fournisseur de synchronisation (OneDrive) dans
    l'Explorateur, publicités comme messages d'information (la synchronisation continue) ;
  - installation automatique d'applications suggérées : sans ce réglage, Windows peut réinstaller de lui-même des
    applications retirées dans « Applications » (une grosse mise à jour de Windows peut encore en remettre) ;
  - suivi des applications lancées, liste de langues envoyée aux sites ;
  - services Télémétrie (DiagTrack) et Fax ;
  - spouleur d'impression **seulement si aucune imprimante réelle** (« Imprimer en PDF » ne fonctionnera plus) ;
  - Recall, **seulement sur un PC Copilot+ où il est activé** : stratégie officielle `DisableAIDataAnalysis`, qui arrête
    les captures d'écran ; les captures déjà enregistrées sont supprimées définitivement (Recall n'est pas désinstallé).
- **Décochés, au choix** :
  - application Copilot (désinstallée pour ton compte, réinstallable depuis le Microsoft Store) ;
  - services Xbox Live (seulement sans application Xbox ni Game Pass) ;
  - géolocalisation (PC fixe) ;
  - échange de mises à jour avec d'autres PC (Optimisation de la distribution, mode « serveurs seulement ») : par
    défaut, Windows n'échange qu'avec les PC de ton réseau local.
- **Laissé de côté** : l'apprentissage automatique de la saisie et de l'écriture manuscrite. Sa stratégie officielle
  supprime les mots déjà appris, et la Restauration ne les ramènerait pas.
- **Jamais touchés** : Windows Search, SysMain, Windows Update, Defender, BITS, audio, Bluetooth, réseau, service des
  accessoires Xbox (manettes).
- **Widgets** : non gérés. Leur stratégie officielle (`HKLM\SOFTWARE\Policies\Microsoft\Dsh`) est verrouillée par
  Windows, même pour un administrateur. Pour masquer le bouton : Paramètres → Personnalisation → Barre des tâches →
  Widgets.

### Démarrage

Les programmes lancés à l'ouverture de session, comme dans l'onglet Démarrage du Gestionnaire des tâches et avec le
même mécanisme : nom et éditeur, compte concerné, tout décoché par défaut. Désactiver ne désinstalle rien et se
réactive depuis Restauration ou le Gestionnaire des tâches. Ne sont jamais proposés : les composants de sécurité de
Windows et ceux des pilotes (magasin de pilotes de Windows, audio Realtek et Waves). Un programme lancé par
l'intermédiaire de Windows (rundll32) affiche son vrai nom et son éditeur, par exemple « Logitech Download Assistant »
au lieu de « Processus hôte Windows (Rundll32) · Microsoft Corporation ». Même chose derrière un lanceur Squirrel
(`Update.exe --processStart …`) : Discord s'affiche « Discord », et non « Update ».

Les applications du Microsoft Store qui se lancent à l'ouverture de session y figurent aussi (par exemple « Intel®
Graphics Software » ou « Terminal »), avec le nom et l'éditeur de leur manifeste. Windows note leur état pour ton
compte avec les valeurs que Microsoft documente (`StartupTaskState`), mais à un emplacement du registre qu'il ne
documente pas, et il n'existe aucun autre moyen de régler la tâche d'une autre application. Aria y lit et y écrit ce
qu'y écrivent les Paramètres de Windows, relevé sur Windows 11 (build 26300) : l'état, et la date de désactivation.

Une application notée « activée » mais jamais ouverte s'affiche « Désactivé », comme dans Windows : il ne lance une
tâche de démarrage qu'une fois l'application ouverte au moins une fois, ou activée à la main dans Paramètres →
Applications → Démarrage. Windows ne dit pas où il garde cette trace ; Aria lit la clé d'activité qu'il crée à la
première ouverture. Une tâche imposée ou interdite par une stratégie n'est pas listée. Non vérifié à ce jour : qu'une
tâche désactivée par Aria reste bien éteinte à l'ouverture de session suivante, et le cas d'une application activée
dans les Paramètres sans jamais avoir été ouverte.

### Applications

33 applications préinstallées par Windows : Clipchamp, Actualités, Météo, Solitaire, Astuces, To Do, Teams, Cartes,
LinkedIn, Mobile connecté, Microsoft 365 Copilot… ; **Assistance rapide** (prise de contrôle à distance, très utilisée
par les arnaques au faux support technique) ; les applications abandonnées que gardent les anciennes installations
(Films et TV, Courrier et Calendrier, Contacts, Skype) ; et les applis tierces installées en promotion sur les PC neufs
(Spotify, Disney+, Netflix, Prime Video, TikTok, Candy Crush, Facebook, Instagram, WhatsApp). Seules celles réellement
installées apparaissent, toutes décochées. La désinstallation ne concerne que ton compte ; la restauration ouvre la page
de l'application dans le Microsoft Store. Xbox, Game Bar, le Store et les outils du quotidien (Photos, Calculatrice,
Bloc-notes, Terminal, Magnétophone…) restent hors liste.

## Réglage GPU

Par NVML, l'interface officielle du pilote NVIDIA. Le pilote garde la main sur la tension : ces réglages ne peuvent
pas dépasser les limites de sécurité de la carte. Au pire, un jeu ou le pilote plante (écran noir quelques secondes).
Un réglage que tu ne gardes pas au démarrage disparaît au redémarrage du PC.

La page a cinq onglets : **Assistant**, **Curseurs**, **Mes profils**, **Garde-fou** et **Ventilateur**. Si l'assistant
a été interrompu (appli quittée, plantage, session fermée), un bandeau en haut de la page le dit avec le réglage
d'avant, et propose de le remettre ou de laisser la carte comme elle est : rien n'est remis sans ta réponse.

### Curseurs

| Réglage | Ce qu'il fait | Bornes d'Aria Cockpit |
|---|---|---|
| Limite de puissance | Plafond de consommation de la carte | plage de la carte |
| Plafond de fréquence | La carte ne dépasse plus cette fréquence, et redescend au repos | de 1 200 MHz au maximum |
| Décalage GPU | Décale la courbe fréquence/tension : plus de MHz à tension égale | ± 300 MHz |
| Décalage mémoire | Fréquence de la mémoire vidéo | − 500 à + 1 500 MHz |

Les curseurs restent verrouillés tant que tu n'as pas coché « J'ai pris connaissance des risques et je règle ma carte
moi-même » ; la case se décoche à chaque ouverture de l'appli. Mieux vaut passer par l'assistant, qui mesure et vérifie
la stabilité.

**Selon la carte** : le plafond de fréquence n'existe qu'à partir de Turing (GTX 16, RTX 20) ; sur une GTX 900 ou 10,
Équilibre cale la limite de puissance sur la consommation mesurée et Économie baisse cette limite. Sur beaucoup de
portables, la limite de puissance est verrouillée par le fabricant : le curseur est alors désactivé, et l'assistant la
laisse telle quelle et ne règle que les fréquences. Elle suit le mode de performance du portable (Lenovo Vantage,
Armoury Crate…), alors fais l'assistant dans le mode où tu joues.

**Undervolt** = décalage GPU positif + plafond à la fréquence haute habituelle en jeu : même fréquence, donc mêmes FPS,
atteinte avec moins de tension, donc moins de watts, de chaleur et de bruit.

- **Appliquer** pose le réglage après la confirmation (avant → après) et une sauvegarde de l'état d'avant.
- **Garder au démarrage de Windows** : la tâche planifiée « Aria Cockpit\Profil GPU » réapplique le réglage à chaque
  ouverture de session (Aria Cockpit en mode silencieux, droits administrateur, sans fenêtre). Elle demande l'appli
  installée dans `Program Files`, et que ce soit ton compte qui donne l'accord. Sans cette case, le réglage s'efface au
  prochain redémarrage.
- **Revenir d'origine** remet la carte à ses **valeurs d'usine** (limite de puissance par défaut lue sur la carte, sans
  plafond ni décalage) et supprime la tâche. Une limite posée avant par un autre outil (NVIDIA App, Afterburner) ne
  compte pas comme origine ; elle reste dans la sauvegarde « Avant réglage GPU », que la page Restauration peut
  remettre.
- **NVIDIA App** : quand son overclock est actif, un encadré le dit sur l'onglet Curseurs. Il se superpose à ton
  réglage : désactive-le dans NVIDIA App avant de régler ou de mesurer.

### Mes profils

Enregistre le réglage des curseurs sous un nom (« Jeu », « Silence »…), ou un résultat de l'assistant avec « Enregistrer
dans Mes profils ». Si tu as quitté l'assistant sans t'en servir, le dernier résultat d'Équilibre reste proposé en haut
de l'onglet, et « Enregistrer ce résultat » le range avec ses FPS et sa validation, sans rien poser sur la carte. « Dans
les curseurs » l'affiche dans l'onglet Curseurs sans rien poser, pour le retoucher ou l'appliquer. Seuls les profils de
la carte en place sont listés, avec la date, le pilote d'alors (« changé depuis » s'il n'est plus le même : à revalider)
et la note du profil. Tes courbes de ventilation enregistrées sont listées sous les profils.

### Garde-fou

Si Windows note un plantage du pilote NVIDIA depuis le réglage posé, un encadré le signale, avec les incidents regroupés
par nature (pour un seul problème, le pilote écrit souvent 5 à 7 lignes dans la même seconde). Un accès mémoire invalide
(l'« illegal memory access » d'une IA locale sous CUDA) vient le plus souvent d'un cœur qui calcule faux, pas de la
mémoire : le conseil est de revenir d'origine, puis de revalider avec un calcul vérifié à pleine puissance.

La carte « Incidents du pilote » liste ceux des 30 derniers jours (50 au plus), chacun avec le réglage en place à ce
moment-là. Le journal de Windows ne dit pas ce que tu faisais : un champ « Ce que tu faisais » le note pour chaque
incident (jeu, IA locale, repos…), enregistré dans `incidents-notes.json`.

« Copier le rapport » met dans le presse-papiers un rapport en Markdown, prêt à coller dans une IA ou dans un message :
carte, pilote, réglage en place et valeurs d'usine, résultat d'Équilibre, profils, historique des réglages (les 40
derniers), puis chaque incident avec le réglage en place à ce moment-là, ton commentaire et ses lignes. Il ne contient
ni le nom du PC, ni celui de l'utilisateur.

### Ventilateur

Une courbe de ventilation remplace celle du pilote : vitesse selon la température du GPU, par les fonctions officielles
de NVML.

- **Courbes toutes faites** : Calme, Équilibré et Intensif (qui reprennent « Silencieux » et « Refroidissement max » de
  la 0.30), ou **Ma courbe** : de 2 à 6 points température → vitesse, de 20 à 95 °C, où la vitesse ne baisse jamais
  quand la température monte. Rien n'est appliqué sans confirmation.
- **Sous le premier point, le pilote garde la main** : les ventilateurs peuvent toujours s'arrêter au repos. Entre les
  points, la vitesse suit la température : elle monte aussitôt, et ne redescend que 3 °C plus bas, de 2 % par seconde au
  plus, pour éviter le va-et-vient. La vitesse ne descend jamais sous le minimum que la carte accepte (souvent 30 %).
- **Garder cette courbe** : enregistre ta courbe sous un nom ; elle apparaît ensuite dans « Mes profils », où tu peux
  l'appliquer ou la supprimer. Les courbes valent pour toutes les cartes (`ventilateur-profils.json`).
- **Sécurités** : plein régime à 85 °C et plus, quelle que soit la courbe ; si la température devient illisible, le
  pilote reprend la main ; si le pilote refuse une vitesse, la courbe s'arrête, rend la main au pilote et la page le
  dit.
- **Qui tient la courbe** : un second processus du même exe (`Aria-Cockpit.exe --ventilation`), lancé depuis l'exe
  installé, règle les ventilateurs une fois par seconde. Il les rend au pilote NVIDIA dès que l'appli se ferme, même
  brutalement. « Revenir à la courbe d'usine », ou quitter Aria Cockpit (menu de l'icône), remet aussi le réglage de
  NVIDIA. La case « Relancer la courbe à chaque ouverture d'Aria Cockpit » la remet en route au lancement suivant ;
  avec « Démarrer avec Windows », elle repart donc avec la session.
- **Un seul pilote à la fois** : si les ventilateurs sont déjà en manuel (MSI Afterburner, logiciel du fabricant…), la
  page le signale ; ferme l'autre outil, sinon les deux se contredisent. « Rendre la main au pilote » les remet en
  automatique.
- La courbe tourne aussi pendant les mesures de l'assistant : choisis « Revenir à la courbe d'usine » avant Équilibre
  pour des mesures comparables aux précédentes.

### L'assistant guidé : Équilibre, puis Économie ou Performance

Pendant l'assistant, la page prend toute la fenêtre : une frise du parcours (Contrôles, Départ, Paliers GPU, Mémoire,
Validation, Résultat), la mesure en direct (température, consommation, fréquence, charge, temps restant), et un tableau
des résultats qui s'allonge à chaque étape jugée. Le banc d'essai ne prend tout l'écran que pour le rendu 3D, puis la
page revient. Échap ou « Arrêter la mesure » arrête la mesure en cours.

**Contrôle avant mesure.** Avant chaque mode, Aria lit (sans rien y écrire) la base de réglages de NVIDIA App. Si son
overclock est actif, il se superposerait aux paliers : l'assistant s'arrête, explique où le désactiver, propose d'ouvrir
NVIDIA App, puis de vérifier à nouveau (ou de continuer quand même, à tes risques). NVIDIA ne publie aucune interface
pour le couper : c'est toi qui le fais. Une limite de puissance posée par un autre outil est aussi signalée : Aria pose
ses propres valeurs pendant les mesures, mais l'outil la reposera au démarrage tant qu'il n'est pas remis par défaut.
Aria regarde aussi qui occupe la mémoire vidéo : un programme qui en garde plus de 1 Go (un LLM chargé, un jeu resté
ouvert) arrête l'assistant de la même façon, avec son nom et sa taille. Il réduirait le test mémoire, fausserait les
mesures s'il travaille, et un réglage en cours d'essai pourrait le faire planter. Ferme-le, puis vérifie à nouveau.
Sur un portable, branche-le sur secteur : sur batterie, la carte est bridée, et la page le signale.

**Mesure faussée = mesure refaite.** Hors du premier plan, le pilote bride le banc (souvent à 30 FPS) : la carte tourne
au ralenti, et tout ce qui en découle (plafond d'Équilibre, paliers, validation) serait faux. Windows refuse parfois le
premier plan au banc, surtout si tu te sers d'une autre fenêtre quand le rendu commence : le banc se montre alors
par-dessus et te demande de cliquer, 30 secondes au plus, avant de mesurer. Il garde l'écran allumé, et note le temps
passé en arrière-plan. Au-delà de 5 secondes ou de 2 % de la mesure (le plus grand des deux), ou si ses FPS restent
collés à une limite alors que la carte n'est pas chargée à 90 %, l'assistant ne juge rien et propose de recommencer la
même mesure. Si le banc d'essai bute sur une limite d'images (V-Sync, limite du pilote), l'assistant refait la mesure à
la définition supérieure pour charger la carte à fond.

Chaque mesure se fait **sur le banc d'essai** (voir plus bas), et seulement sur lui : même scène, même définition et
mêmes contrôles d'un palier à l'autre et d'un mode à l'autre, donc des FPS qui se comparent et des verdicts qui ne
dépendent pas de tes yeux. Le banc est ouvert en Ultra, à la définition de ton écran, puis se ferme à la fin de
l'assistant.

- **Déroulé** : le banc prend tout l'écran pour chaque palier, puis s'efface et rend la page.
- **Verdict** (Équilibre, Performance, validation) : **automatique**. Image ou calcul faux, donnée relue fausse, ou
  plantage du pilote : pas plus fin. Sinon le palier tient et le suivant s'enchaîne.
- **Contrôles de stabilité** : avant le rendu de chaque palier, 1 min de calcul vérifié à pleine puissance, puis 2 min
  de banc. Un palier mémoire est jugé par 2 min de test mémoire, sans banc.
- **Mesures comparées** : fréquence, watts, température et **FPS**.

Économie garde ta décision à chaque palier (la fluidité acceptable, c'est toi qui la juges), avec la perte de FPS
mesurée par le banc.

**Pourquoi des contrôles en plus du rendu 3D.** Un jeu ne sollicite ni le cœur ni la mémoire comme une IA locale ou un
rendu de calcul. Sur la tour de l'auteur, le réglage d'Équilibre validé au banc 3D a donné 17 130 résultats faux en une
minute de calcul à pleine puissance, et des « illegal memory access » au chargement d'un LLM ; aux valeurs d'origine,
aucun écart. Les contrôles du banc s'ajoutent donc au rendu :

- **Auto-contrôle** (20 s, au départ) : des erreurs de calcul et de mémoire sont injectées exprès, le test doit toutes
  les retrouver. Sinon, ses verdicts ne valent rien sur ce PC : l'assistant se fie au seul rendu 3D, et le dit.
- **Calcul vérifié** (1 min) en tête de chaque palier qui touche au cœur : paliers d'Équilibre et d'Économie, réglage de
  base et paliers de Performance. C'est le juge le plus sévère : un palier instable est rejeté en une minute, et le banc
  3D (2 min, 3 pour le réglage de base) tourne ensuite sur une carte déjà chaude. La mesure de départ aux valeurs
  d'usine n'en a pas : c'est la référence.
- **Mémoire vidéo** (2 min, sans banc 3D) pour chaque palier mémoire : 40 s de calcul seul, puis 80 s de mémoire seule.
  Une référence d'une minute au réglage retenu précède le premier palier, pour que +250 soit déjà comparé. Le palier
  échoue au premier mot relu faux, ou s'il ne va pas plus vite que le précédent (au moins 0,5 % de bande passante en
  plus) : au-delà d'un certain point, la GDDR6X corrige ses erreurs en renvoyant les données, et ralentit au lieu de
  planter.
- **Cœurs Tensor** (1 min, cartes RTX seulement, à la validation) : calcul INT8 sur les cœurs Tensor, par l'API CUDA du
  pilote (rien à installer de plus), chaque résultat comparé au calcul exact fait sur le processeur. Un seul résultat
  faux et le réglage est jugé instable : une IA locale donnerait des résultats faux ou planterait. Si le test n'est pas
  possible (pilote sans CUDA, carte sans cœurs Tensor), il est noté « non testé » dans le rapport et ne juge pas le
  palier.
- **Transitions** (2 min, toutes les cartes, à la validation) : un test soutenu à pleine charge ne traverse jamais les
  états bas de la carte, où la fréquence mémoire et la tension du cœur sont ailleurs. Le contrôle fait donc des cycles :
  la mémoire est écrite, la carte se repose 3 s (le pilote redescend), la mémoire est relue, puis des rafales de calcul
  vérifié à 5, 20, 50 et 100 % de charge font traverser les états, la mémoire étant relue après chaque phase. Un mot de
  mémoire faux ou un résultat de calcul différent, et le réglage est jugé instable. Le contrôle relève aussi l'état de
  la carte (par `nvml.dll`) pour prouver qu'elle a bougé : si elle a presque gardé le même état (un autre programme la
  charge, mode « performances maximales »), ou si l'état n'a pas pu être relevé, le verdict est « à surveiller », jamais
  « réussi » sur la foi d'un test qui n'a rien fait traverser. Ne touche à rien pendant ces 2 minutes : le repos compte.
- **Validation** : aux 15 minutes de banc s'ajoutent 2 min de transitions, 1 min de cœurs Tensor (cartes RTX), 2 min de
  calcul vérifié, et 2 min de mémoire si elle est poussée.
- Les tuiles de résultat montrent ce qui a été vérifié : « Calcul vérifié » (exécutions, écarts) et « Mémoire vidéo »
  (bande passante, passes, erreurs).

Échap ou « Arrêter la mesure » pendant un contrôle : le palier n'est pas jugé, l'assistant propose de le refaire.

**Tester le banc d'essai** : sur l'onglet Assistant, un bouton joue ces contrôles en court, puis un rendu 3D en plein
écran, en environ deux minutes. Il dit si un problème vient du banc, du pilote ou du réglage actuel de ta carte, contrôle
par contrôle, et donne un rapport à copier, sans rien d'identifiant. Il ne change aucun réglage de la carte : il marche
donc sans les droits administrateur, et même quand l'appli n'est pas installée. Il ne remplace pas la validation : un
réglage qui passe ce test court peut encore planter en jeu. Il n'essaie pas non plus l'écriture des réglages, que seul
l'assistant éprouve. Si le débit de la mémoire vidéo baisse, le contrôle se refait aussitôt : retrouvé, il écarte la
chauffe de la carte ; resté bas, il est « à surveiller ». Un autre programme qui se sert de la carte peut suffire :
ferme-le et refais le test avant de soupçonner la carte.

Les trois modes :

- **Équilibre** (en premier) cherche les mêmes FPS avec moins de watts. Mesure de départ aux valeurs d'usine, plafond à
  la fréquence haute que la carte atteint régulièrement en jeu (90e centile), puis décalage GPU croissant : + 100,
  + 30, puis + 15 MHz.
- **Économie** cherche encore moins de watts et de bruit. Elle part du réglage d'Équilibre et baisse le plafond :
  environ 5 %, puis 2,5 %, puis 15 MHz, 15 % au plus. À chaque palier, la perte mesurée s'affiche (« Fréquence -5 %,
  -48 W, -6 °C ») et tu décides. Ensuite, en option : la limite de puissance baisse à son tour (voir « Les watts dans
  chaque mode »).
- **Performance** cherche la fréquence la plus haute qui reste stable. Elle part de la courbe d'usine (décalage GPU
  nul), sans plafond, avec la limite de puissance au maximum de la carte ; elle mesure ce réglage de base, puis
  augmente le décalage : + 60, + 30, puis + 15 MHz. Le décalage d'Équilibre ne sert pas de départ : le plafond ne l'a
  éprouvé qu'en bas de la courbe.

Le détail de la recherche :

- **Les watts dans chaque mode** : la limite de puissance n'est qu'un plafond de consommation, elle ne rend pas la carte
  instable. Performance la met donc au maximum dès le départ (à 320 W, Équilibre reste souvent bridé par ses watts),
  cherche le décalage par paliers, et juge ensuite les watts en plus dans son avis. Économie baisse le plafond de
  fréquence : moins de fréquence, c'est moins de tension, donc moins de watts et de chaleur, que la perte affichée à
  chaque palier compte (FPS, W, °C). Le plafond garde une fréquence régulière ; une limite de watts garantit en plus une
  consommation maximale, donc un maximum de chaleur et de bruit, même dans les scènes les plus lourdes, où la fréquence
  varie alors davantage. C'est pourquoi, après le plafond, Économie propose **« Baisser les watts »** (facultatif) : la
  limite de puissance descend par paliers, en partant de la consommation mesurée au plafond retenu (au-dessus, elle ne
  changerait rien), puis d'environ 10 %, 5 % et 5 W, sans passer sous 60 % de la valeur d'usine. Chaque palier se mesure
  comme les autres, et tu juges la perte. Sur les cartes sans plafond (Maxwell, Pascal), c'est directement la limite de
  puissance qui baisse.
- **Avis d'Aria à la fin de Performance** : le gain est comparé au réglage d'Équilibre (FPS, watts, température, FPS par
  watt). Moins de 3 % de FPS en plus, ou plus de 3 W par FPS gagné : « ne vaut pas le coup », et « Revenir à Équilibre »
  passe en tête ; au moins 8 % pour 3 W par FPS au plus : « vaut le coup » ; entre les deux : « gain réel mais cher ».
  Les mesures d'Équilibre viennent de sa validation de 15 minutes si elle a réussi.
- **Équilibre débloque les deux autres.** Son résultat (réglage retenu, mesure de départ, jeu, carte, pilote) est gardé
  dans `equilibre.json` : Économie part de lui, Performance en garde le décalage mémoire, et tous deux se comparent à la
  même mesure. Il ne vaut que pour la carte qui l'a produit ; après une mise à jour du pilote, refaire Équilibre est
  conseillé.
- **Recherche du grossier vers le fin** : grands pas tant que ça tient, puis pas moyens à partir du dernier palier
  stable, puis un dernier affinage (exemple : +100 ✓, +200 ✓, +300 ✗, +230 ✓, +260 ✗, +245 ✓).
- **Marge de sécurité** : le résultat garde toujours un cran sous le dernier palier stable, même quand tout a tenu
  jusqu'à la borne : 15 MHz pour le décalage GPU (Équilibre, Performance), 250 MHz pour la mémoire. Dans l'exemple,
  +230 est gardé plutôt que +245.
- **Verdict à chaque palier** : automatique pour Équilibre et Performance (images, calculs, mémoire, plantage) ; pour
  Économie, la perte jugée acceptable ou non, c'est toi (un calcul faux ou un plantage y reste automatique). Un plantage
  du pilote détecté par Windows fait passer à un palier plus prudent.
- **Équilibre fait toujours le parcours complet** : paliers du cœur, puis paliers mémoire, puis validation de 15
  minutes, sans question entre les étapes (environ 45 minutes sur une RTX 4080 SUPER). C'est lui qui sert de base aux
  deux autres modes.
- **Mémoire** : paliers de + 250 MHz jusqu'à + 1 000, chacun avec son test de la mémoire vidéo. Toujours testée par
  Équilibre, en option à la fin de Performance.
- **Validation de 15 minutes** sur le réglage retenu, avant de le garder (enchaînée par Équilibre, conseillée pour les
  autres) : un réglage peut tenir 3 minutes et lâcher au bout d'un quart d'heure. En cas de problème, il recule encore
  d'un cran (la mémoire, si c'est elle qui a relu faux).
- **À la fin, c'est toi qui choisis** : garder au démarrage, garder jusqu'au redémarrage, ou tout annuler. Tu peux aussi
  « Enregistrer comme profil » et « Voir le rapport ».
- **Rapport de chaque passage** : à la fin de chaque mode, terminé ou abandonné, Aria écrit `reglage-gpu_<date>.txt`
  dans le dossier `Rapports`. On y trouve la conclusion d'Aria (gain en FPS et en watts, où et pourquoi chaque recherche
  s'est arrêtée, validation, comparaison avec l'Équilibre précédent, conseil), le tableau départ / résultat, le déroulé
  palier par palier avec la raison de chaque verdict (calculs faux, mémoire pas plus rapide, plantage, mesure
  faussée…), les contrôles du résultat et les incidents du pilote notés par Windows pendant le passage.

Limites connues : le décalage s'applique à toute la courbe, y compris aux basses tensions du bureau, alors que les
mesures se font surtout à pleine charge ; le contrôle des transitions de la validation fait traverser les états bas
pendant quelques cycles, pas toutes les situations du bureau, et le garde-fou signale un éventuel plantage au repos
après coup. Il suit la première carte NVIDIA de même nom : avec deux cartes identiques, il peut relever l'autre. Le
rendu du banc ne sollicite ni les cœurs de ray tracing ni les cœurs Tensor (DLSS) : un jeu qui s'en sert peut révéler un
réglage que le banc n'a pas vu. Le contrôle des cœurs Tensor de la validation ne couvre que le mode INT8 : les modes
FP16, BF16 et FP8 qu'utilisent aussi les IA locales ne sont pas testés. Les contrôles de calcul, de mémoire et de cœurs
Tensor réduisent le risque sous une IA locale ou un rendu, sans le supprimer : essaie ton usage réel avant de garder un
réglage au démarrage.

## Banc d'essai

Le banc d'essai est le même exe, lancé avec `--banc` (et `--banc --serveur` pour l'assistant, qui le garde ouvert d'une
passe à l'autre). Il dessine une scène 3D générée par le programme (rien à télécharger) : terrain et montagnes, ville de
tours aux fenêtres éclairées, soleil de fin de journée avec ombres portées, lumières néon, occlusion ambiante, halo
lumineux. Il tourne dans son propre processus : si un réglage fait planter le pilote, Aria Cockpit reste debout et le
constate. Direct3D 12, rendu interne en 1080p, 1440p ou 4K, affichage sans V-Sync quand Windows le permet.

L'image du banc remplit les écrans larges. Sur un écran plus large que le 16:9, les FPS ne se comparent donc pas à ceux
de la 0.30 ; sur un écran 16:9, ils restent comparables.

| Préréglage | Terrain | Objets | Ombres | Lumières néon | Occlusion ambiante | Halo |
|---|---|---|---|---|---|---|
| Faible | 256² | 4 096 | 1024 px, nettes | 8 | non | non |
| Moyen | 512² | 12 100 | 2048 px, adoucies | 32 | 8 échantillons | 3 niveaux |
| Élevé | 768² | 28 900 | 4096 px, adoucies | 64 | 12 échantillons | 4 niveaux |
| Ultra | 1024² | 57 600 | 4096 px, très adoucies | 96 | 16 échantillons | 5 niveaux |

- **Vérification des images** : une image de contrôle (toujours le même instant de la scène) est calculée après la
  chauffe, puis recalculée toutes les 3 secondes et comparée au pixel près. Sur une carte stable, le résultat est
  identique. En cas d'écart, l'image est recalculée aussitôt : si elle redonne exactement le même résultat, c'est le
  pilote qui a réoptimisé ses shaders (calcul différent mais stable) et la référence est mise à jour ; sinon, c'est une
  erreur de calcul, typique d'un undervolt ou d'un overclocking trop poussé.
- **Mesures** : FPS moyens et médians, 1 % les plus bas, temps par image, saccades. Les premières secondes de chaque
  passe (la chauffe, 3 s) ne comptent pas : montée en fréquence.
- **Contexte** : alimentation (secteur ou batterie), fréquence de l'écran ; une mesure collée à une limite (V-Sync,
  limite d'images du pilote, 60 ou 30 FPS) est signalée « plafonnée » : la carte n'y est pas mesurée à fond. Le temps
  passé hors du premier plan est noté aussi : le pilote bride alors la fenêtre.
- **Rapport** : le banc écrit son rapport (carte, pilote, contexte, résultats, erreurs) en JSON sur sa sortie standard,
  que l'appli lit. Il n'écrit aucun fichier, et ne doit rien écrire à un chemin reçu de l'extérieur.
- **Contrôles de stabilité** (`--calcul`, `--vram`, `--tenseurs`, `--transitions`), dans une petite fenêtre au lieu du
  rendu 3D. Le calcul vérifié fait faire à un million de fils la même longue chaîne de multiplications-additions, et
  compare chaque résultat à celui de la première exécution. Le test mémoire écrit 70 % de la mémoire vidéo libre, sans
  dépasser ce qui reste vraiment libre sur la carte moins 1 Go (les autres programmes comptent : un test qui déborde
  passe en mémoire système et ne mesure plus que le PCIe). Chaque mot reçoit une valeur calculée d'après l'adresse et la
  passe ; le test relit tout et compte les écarts sur la carte elle-même, une passe sur deux dans un ordre mélangé,
  comme l'inférence d'un LLM. Avec `--vram`, le calcul tourne seul le premier tiers du temps, puis la mémoire seule,
  pour une bande passante propre. Avec `--tenseurs`, chaque warp de la carte multiplie en boucle des tuiles 16 × 16
  d'entiers INT8 prises dans un réservoir de 64 paires, sur les cœurs Tensor (instructions `wmma` d'un noyau PTX
  embarqué en texte, que le pilote compile lui-même : `nvcuda.dll` suffit, sans le kit CUDA). L'INT8 vers INT32 est
  exact, sans arrondi : le résultat attendu se calcule sur le processeur, et chaque résultat relu qui en diffère est
  compté. Le test vise la même carte que le banc et demande une carte Turing ou plus récente (RTX 20, capacité de calcul
  7.5). Avec `--transitions`, 0,5 à 2 Gio de mémoire sont écrits, puis la carte alterne repos de 3 s et quatre phases de
  3 s (rafales de calcul vérifié à 5, 20, 50 et 100 % de charge, même shader et même référence que `--calcul`), la
  mémoire étant relue après le repos et après chaque phase ; l'état de performance et les fréquences du cœur et de la
  mémoire sont relevés toutes les 100 ms (NVML, lecture seule). Le rapport gagne une section `stabilite` : statut
  (`reussi`, `attention`, `echec`), raisons, exécutions et écarts, passes, mots faux, bande passante, et pour les cœurs
  Tensor exécutions, résultats faux, débit médian (en TOPS, une information, pas un verdict) ou raison du « non
  testé » ; pour les transitions cycles, mots faux, écarts de calcul, états observés, plages de fréquence et nombre de
  changements, phase par phase.

Lancement à la main (Échap arrête). Sans option, le banc fait l'Élevé en 1080p, 1440p puis 4K, 20 secondes chacune :

```text
Aria-Cockpit.exe --banc [--qualite faible|moyen|eleve|ultra|tout] [--def 1080|1440|2160|tout] [--duree secondes]
                 [--fenetre] [--calcul|--vram|--tenseurs|--transitions] [--auto-controle] [--precedent Go/s]

Aria-Cockpit.exe --banc --qualite tout --def 1440      Les quatre préréglages en 1440p
Aria-Cockpit.exe --banc --qualite ultra --def 4k --duree 60 --fenetre
Aria-Cockpit.exe --banc --calcul --duree 60            Calcul vérifié à pleine puissance
Aria-Cockpit.exe --banc --vram --duree 90              Calcul seul (un tiers du temps), puis mémoire vidéo seule
Aria-Cockpit.exe --banc --vram --precedent 702.4       Idem, et la bande passante doit dépasser 702,4 Go/s
Aria-Cockpit.exe --banc --tenseurs --duree 60          Cœurs Tensor : calcul INT8 vérifié bit à bit (RTX 20 et plus)
Aria-Cockpit.exe --banc --transitions --duree 120      Repos et rafales de plus en plus chargées
Aria-Cockpit.exe --banc --auto-controle                Erreurs injectées exprès : le test doit toutes les retrouver
```

La durée va de 5 à 3 600 secondes. Pour le développement, `cargo run -p aria-banc --release --example banc -- --fenetre`
lance le même banc sans l'appli.

## Mises à jour du PC

La page « Mises à jour » ne se connecte à rien tant que tu n'as pas cliqué sur un bouton de recherche. Elle est
distincte de la mise à jour d'Aria Cockpit lui-même (voir « Mises à jour » plus bas).

- **Pilote NVIDIA** : comparaison du pilote installé avec le dernier pilote Game Ready, par le service de recherche du
  site NVIDIA (non officiel) et la table des modèles de
  [ZenitH-AT/nvidia-data](https://github.com/ZenitH-AT/nvidia-data), lue en ligne ou, sinon, dans la copie embarquée.
  « Télécharger » et « Notes de version » ouvrent le site de NVIDIA dans ton navigateur ; l'installation reste celle de
  NVIDIA.
- **Windows Update** : interface officielle de Windows (agent Windows Update). Cochées d'office : sécurité, correctifs,
  antivirus. Jamais cochés d'office : pilotes proposés par Windows Update, nouvelles versions de Windows, préversions.
  Sous chaque mise à jour : la description de Microsoft, le nombre de failles de sécurité corrigées (CVE) et un lien
  vers l'article de Microsoft. L'installation se fait une mise à jour à la fois, après un point de restauration
  Windows ; une mise à jour ne se désinstalle pas depuis Aria Cockpit.
- **Historique de Windows Update** : les dernières opérations, y compris ce que Windows fait seul en arrière-plan
  (Microsoft Store, plateforme de sécurité…), avec leur résultat et un lien « Plus d'infos ». Les définitions Defender,
  installées plusieurs fois par jour, sont regroupées : seule la plus récente est affichée.
- **Applications (winget)** : le gestionnaire de paquets officiel de Windows. Une ligne mal lue n'est jamais proposée,
  et la page dit pourquoi certaines applications ne sont pas proposées. Tu peux lire les notes de version de l'éditeur
  quand le paquet en donne (`winget show`). Les mises à jour se font en silence, une à la fois, après un point de
  restauration Windows. **Winget ne ferme pas les applications ouvertes** : une application ouverte peut refuser sa mise
  à jour ; ferme-la, puis réessaie.
- **BIOS** : la version installée et un lien de recherche chez le fabricant de la carte mère ; il n'est jamais mis à
  jour par Aria Cockpit, qui ne sait pas non plus s'il en existe un plus récent.

## Nettoyage

L'analyse ne touche à rien. Seuls les éléments que tu coches sont nettoyés, un à la fois, avec un rapport
`nettoyage_<date>.txt` dans `Rapports`.

Cochés d'office :

- **Fichiers temporaires** (utilisateur et Windows) : fichiers ni créés ni modifiés depuis 7 jours ; ceux en cours
  d'utilisation sont ignorés.
- **Cache d'Optimisation de la distribution** : `Delete-DeliveryOptimizationCache` (commande officielle).
- **Anciens composants des mises à jour** : `DISM /Online /Cleanup-Image /StartComponentCleanup`, sans `/ResetBase`.

Décochés :

- **Caches de shaders anciens** (plus de 30 jours) : fichiers ni créés ni modifiés depuis 30 jours ; les caches
  récents sont gardés.
- **Caches de shaders** (NVIDIA, DirectX…) : tous les caches ; à vider en cas de saccades après une mise à jour du
  pilote.
- **Rapports de plantage** (minidumps, blocages du pilote graphique) : utiles pour diagnostiquer un écran bleu ou un
  blocage du pilote.
- **Miniatures de l'Explorateur** : vidées par Nettoyage de disque (`cleanmgr /sagerun`) ; elles se reconstruisent à
  l'ouverture des dossiers.
- **Ancienne installation de Windows** (`Windows.old`) : vidée par Nettoyage de disque (`cleanmgr /sagerun`) ; plus de
  retour à la version précédente.

`Windows.old` n'apparaît que si le dossier existe. Garde-fous : seuls ces emplacements sont touchés ; aucun lien
(jonction, lien symbolique) n'est suivi ; une racine dangereuse (racine du disque, dossier Windows, profil, Program
Files…) est refusée ; le dossier `TEMP` n'est accepté que s'il s'appelle bien « Temp ». La corbeille et les documents ne
sont jamais touchés. **Une suppression est définitive** : les fichiers supprimés ne passent pas par la corbeille, et la
page Restauration ne les ramène pas.

L'âge d'un fichier est la plus récente de sa date de création et de sa date de modification : un fichier sorti
aujourd'hui d'une archive garde la date de modification d'origine, parfois vieille de plusieurs années, et serait
supprimé à tort sur cette seule date. Pour les caches de shaders, Windows ne dit pas quand un cache a servi pour la
dernière fois : un jeu lancé souvent mais dont le cache n'a pas changé depuis un mois recompilera ses shaders, avec
quelques saccades à ses premières parties. Le cache de shaders NVIDIA grossit sans limite quand sa taille est réglée sur
« Illimité » (ce qu'Aria propose dans Optimisation) : c'est le prix de l'absence de recompilation. Les caches cochés
ensemble ne sont comptés qu'une fois dans le total. Le fichier de la veille prolongée (`hiberfil.sys`) ne se supprime
pas ici : il se libère par le réglage « Veille prolongée et démarrage rapide » d'Optimisation, qui se restaure.

Les miniatures sont vidées par Nettoyage de disque, et non fichier par fichier : l'Explorateur garde ces fichiers
ouverts. Deux éléments ne sont pas proposés : les journaux de l'installateur de composants (`Logs\CBS`), que Windows
renouvelle lui-même, et le cache de téléchargement de Windows Update, pour lequel Aria n'a pas trouvé de commande
officielle.

## Espace disque

La page montre tes disques et ce qui prend la place, du plus gros au plus petit, dans plusieurs vues. L'analyse ne modifie
et ne supprime rien, et la page n'a pas besoin des droits administrateur.

- **« Analyser tout le PC »**, un seul disque, ou un dossier que tu choisis. La première fois que tu ouvres la page
  après avoir lancé Aria Cockpit, l'analyse de tout le PC part seule ; la case se décoche dans Paramètres. Elle ne part
  jamais au démarrage de l'appli.
- **Carte et anneau** : sur la carte, chaque rectangle a la surface de ce qu'il pèse ; l'anneau montre les huit éléments
  les plus lourds d'un dossier, et leur part. Un clic choisit un élément, un second clic ouvre le dossier ; le chemin
  au-dessus permet de remonter. Les éléments trop légers sont réunis.
- **Un seul choix pour toutes les vues** : ce que tu choisis sur la carte, l'anneau, le tableau, dans la liste des plus
  gros fichiers ou dans les résultats d'une recherche se retrouve dans les autres.
- **Plus gros fichiers** : les 1 000 plus gros de l'analyse, triables, avec leur dossier.
- **Types et âge** : ce que pèsent les vidéos, les images, les archives… et leurs extensions, puis les fichiers selon
  leur dernière modification. Pour toute l'analyse, ou pour le dossier choisi, qui est alors relu.
- **Recherche** : des fichiers, des dossiers ou les deux, par nom, taille, date de modification et type, dans toute
  l'analyse ou dans le dossier choisi. Un morceau du nom suffit ; `*` et `?` remplacent des caractères, « ; » sépare
  plusieurs noms, et une case accepte une expression régulière. Les dossiers déjà analysés sont relus : un fichier
  arrivé depuis se trouve, un dossier créé depuis demande une nouvelle analyse. Les 10 000 résultats les plus lourds
  sont montrés, les autres sont comptés.
- **Filtres**, pour la prochaine analyse : ignorer des dossiers ou des fichiers, ne compter que certains noms, une
  taille ou un âge minimum. Toutes les vues suivent, la recherche aussi, et la page rappelle ce qui n'est pas compté.
- **Le tableau** : ouvre un dossier pour voir ce qu'il contient. La barre en fond de ligne est sa part du dossier qui le
  contient. Un clic sur le titre d'une colonne trie. Au-delà de 500 lignes, le reste est réuni en une seule ; l'élément
  choisi, lui, reste visible.
- **Deux tailles** : « Taille » est celle des fichiers ; « Sur le disque », la place qu'ils occupent vraiment (un
  fichier compressé, ou resté en ligne dans OneDrive, en prend moins).
- **« ↗ »** montre l'élément dans l'Explorateur, sans l'ouvrir.
- **« Annuler »** arrête l'analyse ou la recherche et garde ce qui a déjà été lu ; la page le dit. Les deux continuent
  si tu changes de page.

Le résultat reste en mémoire, jamais sur le disque : il disparaît quand tu quittes l'appli, ou quand la fenêtre est
restée cachée un quart d'heure.

### Mettre à la corbeille

À partir de la version qui suivra la 0.33.1, tu peux aussi faire de la place depuis cette page :

1. **Coche** des fichiers ou des dossiers dans le tableau, dans les plus gros fichiers ou dans les résultats d'une
   recherche. Sur la carte ou l'anneau, choisis l'élément, puis « Cocher pour la corbeille ». Une barre en bas de la page
   dit combien d'éléments sont cochés et ce qu'ils pèsent.
2. **« Mettre à la corbeille… »** montre d'abord ce qui va partir, les cent éléments les plus lourds nommés, et ce qui
   restera à sa place, avec la raison. Rien ne bouge avant ton accord.
3. **Après**, un bilan dit ce qui est parti et ce qui est resté. Les vues suivent, sans nouvelle analyse.

Un dossier part avec tout ce qu'il contient, y compris ce qu'un filtre avait laissé de côté : l'aperçu le rappelle.
« Annuler » s'arrête entre deux lots d'éléments ; ce qui est déjà dans la corbeille y reste.

**Rien n'est effacé pour de bon.** Tout se remet en place depuis la corbeille de Windows, et la place n'est rendue qu'une
fois que tu l'as vidée. Ce qu'elle ne garderait pas reste à sa place : un élément trop gros pour elle ou qui la ferait
déborder, une clé USB, un dossier réseau, un fichier resté en ligne dans OneDrive, un disque où elle est coupée.

**Ce qui ne part jamais d'ici** :

- Windows, les programmes, leurs données communes et les fichiers de démarrage, avec tout leur contenu ;
- les dossiers des autres comptes, et les données des applis Aria ;
- ton dossier personnel, `AppData`, le Bureau, Documents, Téléchargements, Images, Musique, Vidéos et OneDrive eux-mêmes
  (ce qu'ils contiennent se choisit) ;
- un dossier qui contient l'un d'eux, et un disque entier.

### Doublons

À partir de la version qui suivra la 0.33.1, l'onglet « Doublons » trouve les fichiers identiques, dans toute l'analyse ou
dans le dossier choisi :

1. **Choisis la taille minimum** (1 Mo au départ), puis « Chercher les doublons ». Les fichiers de même taille sont
   comparés par leur début et leur fin, puis lus en entier : un doublon annoncé est identique octet pour octet (SHA-256).
   Sur un gros disque, cette lecture peut durer. « Annuler » l'arrête, et rien n'est alors annoncé.
2. **Coche les copies en trop**, une par une ou toutes à la fois : garde la plus ancienne, la plus récente, ou celles d'un
   dossier (« Garder ce dossier »).
3. **« Mettre à la corbeille… »**, comme pour le reste.

**Une copie au moins reste toujours.** La dernière ne se coche dans aucune vue. Juste avant d'agir, l'appli relit en entier
une des copies qui restent, et empêche les autres programmes de la changer le temps de l'envoi. Si aucune ne se relit, ou
si le fichier à envoyer a changé depuis la recherche, rien ne part. Un dossier que tu coches part, lui, avec tout ce qu'il
contient, doublons compris.

Restent de côté : les copies que Windows ou un programme protège (elles sont montrées et comptent comme gardées), les
fichiers restés en ligne dans OneDrive, que la lecture téléchargerait, et les autres noms d'un même fichier (liens
physiques), qui ne prennent pas de place en plus.

## Restauration

Une sauvegarde des valeurs d'origine est créée avant chaque application de réglages (page Optimisation), et la première
fois que tu règles la carte (page Réglage GPU, sauvegarde « Avant réglage GPU »). La page Restauration liste ces
sauvegardes (date, motif, nombre de réglages) : choisis-en une, coche les réglages à remettre (valeur actuelle → valeur
sauvegardée), puis « Restaurer ». Une restauration suit le même parcours qu'une application de réglages : nouvelle
sauvegarde des valeurs actuelles, point de restauration Windows, vérification. Elle peut donc elle-même être annulée. Le
bouton « Créer un point de restauration Windows » en fait un à la demande.

La restauration remet des réglages, pas des fichiers : elle ne ramène ni ce que le Nettoyage a supprimé, ni une
application désinstallée (elle ouvre alors sa page dans le Microsoft Store).

## L'icône de la zone de notification

Tant qu'Aria Cockpit tourne, son icône est à côté de l'horloge (dans le petit chevron « ^ » tant que tu ne l'as pas
épinglée). Elle dit d'un coup d'œil ce que l'appli a d'actif :

| Icône | Ce que ça veut dire |
| --- | --- |
| Délavée | Rien d'actif : les ventilateurs sont au pilote |
| Pleine | Une courbe de ventilation est en place |
| Pastille orange | La courbe de ventilation s'est arrêtée sans que tu l'aies demandé |
| Pastille cyan | Une opération est en cours (analyse du PC, réglages, assistant GPU, nettoyage, mises à jour) |
| Pastille bleue | Une mise à jour d'Aria Cockpit est disponible |

Une seule pastille à la fois, par ordre de priorité : orange, puis cyan, puis bleue. L'infobulle dit la même chose en
une ligne.

- **Clic gauche** : rouvre la fenêtre. **Clic droit** : un menu en blocs. « Ouvrir Aria Cockpit » ; « État » (avec
  « Voir la mise à jour » quand il y en a une) ; « Aller à » Mon PC, Diagnostic, Optimisation, Nettoyage, Restauration,
  Espace disque ou Paramètres ; la case « Démarrer avec Windows » ; « Quitter Aria Cockpit ».
- **Fermer la fenêtre** (la croix) range Aria Cockpit dans son icône : l'appli reste en marche, et les ventilateurs
  gardent leur courbe.
- **« Quitter Aria Cockpit »**, dans le menu de l'icône, l'arrête pour de bon : la courbe de ventilation rend la main au
  pilote. Ton réglage GPU, lui, reste sur la carte. `Aria-Cockpit.exe --quitter` fait la même chose depuis un terminal.
- **Relancer l'exe** ramène la fenêtre déjà ouverte : Aria Cockpit ne tourne qu'en un exemplaire.

### Démarrer avec Windows

Dans la page Paramètres ou dans le menu de l'icône, **« Démarrer avec Windows »** (désactivé par défaut) lance Aria
Cockpit à chaque ouverture de session, rangé dans son icône, sans fenêtre : une entrée du registre lance la fenêtre
sans droits, et une tâche planifiée, aux privilèges les plus élevés, lance à côté d'elle le processus qui fait ce qui
les exige. Aucune demande de Windows n'apparaît alors à l'ouverture de session. Cocher ou décocher l'option demande
ton accord. Désactiver l'option supprime la tâche.

- **Courbe de ventilation** : avec « Relancer la courbe à chaque ouverture d'Aria Cockpit », elle repart avec la
  session. Si tu lances l'appli à la main, Windows demande alors ton accord dès l'ouverture.
- **Réglage GPU** : rien ne change, il est réappliqué par sa propre tâche (« Garder au démarrage », page Réglage GPU).

## Version console

La version console est dans le même exe, sans fenêtre : elle suit le même parcours que la page Optimisation, avec les
mêmes réglages, les mêmes sauvegardes et le même point de restauration. Pour régler ou restaurer, elle demande les
droits administrateur à Windows et doit être installée dans `Program Files` ; la simulation et l'aide s'en passent. Elle
ouvre sa propre console :

```text
Aria-Cockpit.exe --console                       Diagnostic, état des réglages, choix par numéros, application
Aria-Cockpit.exe --console --simulation          Montre tout ce qui serait proposé, sans rien modifier
Aria-Cockpit.exe --console --restaurer [nom]     Revient aux valeurs d'une sauvegarde
Aria-Cockpit.exe --console --aide                Affiche l'aide
```

Elle écrit un rapport `console_<date>.txt` dans `Rapports`.

## Où sont tes données

Tout est dans `%USERPROFILE%\.Aria-Cockpit`, que les Paramètres ouvrent avec « Ouvrir le dossier des données », sauf
l'appli elle-même, qui est dans `C:\Program Files\Aria-Cockpit` :

- `reglages.json` : tes réglages ;
- `journal.json` : les 500 dernières opérations ;
- `Sauvegardes\` : les sauvegardes des valeurs d'origine (une par application de réglages) et la copie de tes données
  de la 0.30 faite à la reprise ;
- `Rapports\` : les rapports texte de l'assistant (`reglage-gpu_<date>.txt`), du nettoyage (`nettoyage_<date>.txt`) et
  de la version console (`console_<date>.txt`), et les fiches PC (`fiche-pc_<date>.html`) ;
- `gpu-profile.json` et `gpu-profile.log` : le réglage GPU en place et son journal ;
- `profils.json` : tes profils GPU ; `equilibre.json` : le résultat d'Équilibre ; `incidents-notes.json` : tes notes sur
  les incidents du pilote ; `assistant-en-cours.json` : la marque d'un assistant en cours (elle disparaît à sa fin) ;
- `ventilateur.json` : la courbe de ventilation choisie ; `ventilateur-profils.json` : tes courbes enregistrées ;
- `cache\` : ce que l'appli recrée au besoin.

Aria Cockpit ne garde aucun secret : le dossier `secrets\`, créé par le socle commun aux applis Aria, reste vide.
Aucune sauvegarde ni aucun rapport n'est supprimé automatiquement : c'est à toi de faire le ménage dans
`Sauvegardes\` et `Rapports\`. Supprimer le dossier entier efface tes réglages et tes données : l'appli repart à
neuf. Pour retirer l'appli elle-même, passe d'abord par « Désinstaller ».

## Désinstaller

Dans les Paramètres, le panneau « Installation » a un bouton « Désinstaller ». Il retire ce que l'appli a écrit hors de
son dossier de données : le démarrage avec Windows (sa tâche planifiée), la tâche planifiée du réglage GPU gardé au
démarrage (Windows demande ton accord si elle existe), le raccourci du Bureau s'il pointe vers elle, et le dossier
`C:\Program Files\Aria-Cockpit` en entier, une fois l'appli fermée.

Tes données restent dans `%USERPROFILE%\.Aria-Cockpit`, et l'appli te dit où elles sont. La case « Supprimer aussi mes
données », décochée d'office, les efface une fois l'appli fermée (profils GPU, courbes de ventilation, notes sur les
incidents du pilote, rapports, réglages, journal et sauvegardes compris, sans retour possible).

Une chose ne part pas toute seule, si tu venais de la 0.30 : la tâche « Aria Cockpit\Limite de charge ». Tant qu'elle
est active, elle lance une copie de la 0.30, gardée dans `C:\Program Files\Aria Cockpit`, qui repose l'ancienne limite
(supprime la tâche dans le Planificateur de tâches, puis ce dossier).

## Mises à jour

Au lancement, l'appli regarde s'il existe une nouvelle version : une seule requête, vers la page des versions de ce
dépôt sur GitHub, sans rien qui t'identifie. La case « Chercher une nouvelle version au lancement », dans les
Paramètres, coupe cette recherche.

À partir de la version qui suivra la 0.33.1, si l'appli reste dans son icône près de l'horloge, elle regarde ensuite une
fois par jour. La même case coupe tout ; elle s'appelle alors « Chercher une nouvelle version au lancement, puis une fois
par jour ».

Quand une version plus récente existe, un bandeau « Mise à jour disponible » s'affiche en haut de la fenêtre ; « Voir »
ouvre le détail et les notes de version. Rien ne se télécharge ni ne s'installe sans ton clic sur « Installer la mise à
jour » ; Windows demande ton accord. L'appli télécharge alors le zip de la version depuis la release de ce dépôt, en
HTTPS, vérifie sa taille et son
empreinte SHA-256, garde la version actuelle dans `C:\Program Files\Aria-Cockpit\versions\`, met la nouvelle à sa place
et se relance. Si l'assistant du Réglage GPU est en cours, la mise à jour est refusée : réessaie quand il a fini.

Pour revenir à la version gardée : quitte l'appli, puis copie, avec les droits administrateur, les fichiers de
`C:\Program Files\Aria-Cockpit\versions\<version>\` à la place de ceux de `C:\Program Files\Aria-Cockpit`.

**Depuis la 0.30** (la version C# et WPF, que cette version remplace) : la 0.30 installe elle-même la 0.31.2, par son
bouton de mise à jour, comme ses précédentes versions, puis relance la nouvelle. Elle garde la version d'avant dans
`%USERPROFILE%\.Aria-Cockpit\Sauvegardes\versions\` si tu avais la 0.30.0, dans
`C:\Program Files\Aria-Cockpit\versions\` si tu avais la 0.30.1. Si l'appli était encore rangée dans ton dossier
utilisateur, la 0.31 propose ensuite de s'installer dans `C:\Program Files\Aria-Cockpit`. Si la 0.30 démarrait avec
Windows, quitte-la et rouvre-la depuis son exe avant de mettre à jour ; la 0.31 demande ensuite, à son premier
lancement, si elle démarre avec Windows à la place de l'ancienne.
Si la 0.30 avait réservé ses données aux administrateurs, la 0.31 rend ce dossier à ton compte (Windows peut te
demander ton accord, une fois) et désactive les tâches de démarrage de la 0.30, dont celle qui reposait la limite de
charge ASUS ou Lenovo à chaque ouverture de session. Si ton dossier n'était pas réservé et que cette tâche est encore
active, la 0.31 installée te demande, à un lancement à la main, si elle la désactive ; réponds « Non » pour la garder.
Tes données
sont reprises sur place dans `%USERPROFILE%\.Aria-Cockpit` : les réglages (fond animé, recherche de mise à jour) et le
journal sont repris, après une copie du dossier dans `Sauvegardes\` ; tes profils GPU, tes courbes de ventilation, tes
sauvegardes, tes rapports et le résultat d'Équilibre restent à leur place. L'assistant de premier lancement dit ce qui a
été repris et ce qui ne l'a pas été (le choix de ce que fait la croix de la fenêtre, et l'usage sans installation,
n'existent plus). Ce qui ne revient pas : les pages « Analyse de performance » et « Rapports », la limite de charge des
portables ASUS et Lenovo, la version « légère » et le zip « autonome », `Aria-Bench.exe` et `Aria.Cli`.

## Sécurité

- **Droits** : la fenêtre tourne sans les droits administrateur. Ce qui les exige est fait par un second processus du
  même exe, installé dans `C:\Program Files\Aria-Cockpit`, lancé avec ton accord et arrêté avec l'appli. Il n'a qu'une
  liste fermée d'opérations, ne reçoit ni chemin, ni commande, ni clé de registre, et revérifie ce qu'il reçoit : le
  détail est dans [docs/FICHE.md](docs/FICHE.md).
- **Données traitées comme non fiables** : `%USERPROFILE%\.Aria-Cockpit` est lisible et modifiable par un programme
  lancé sous ton compte. L'appli n'y charge aucun code, n'y lance aucune commande, et valide chaque valeur qu'elle y lit
  avant de s'en servir.
- **Écritures hors du dossier de données** (liste complète dans [docs/FICHE.md](docs/FICHE.md)) : l'appli installée, le
  raccourci du Bureau, les tâches planifiées (démarrage avec Windows, réglage GPU au démarrage), la limite de charge des
  portables Dell et HP (BIOS), le profil global du pilote NVIDIA, les réglages de la carte et de ses ventilateurs par
  NVML, le registre et les services Windows, les programmes au démarrage, les applications préinstallées, la veille
  prolongée (`powercfg`), les points de restauration, Windows Update et winget, et les éléments du nettoyage.
- **Connexions sortantes** : `api.github.com`, puis `github.com` et son hôte de téléchargement, pour chercher et
  télécharger une nouvelle version (la recherche se décoche) ; `gfwsl.geforce.com` pour le dernier pilote NVIDIA, et
  `raw.githubusercontent.com` pour la table des cartes NVIDIA, sur ton clic dans la page Mises à jour ; Windows Update
  et winget, appelés par Windows, sur ton clic. Quelques pages s'ouvrent dans ton navigateur sur un clic (recherche d'un
  BIOS, notes et téléchargement d'un pilote, article d'une mise à jour) : l'appli ne les charge pas elle-même. **Aucune
  télémétrie** : rien n'est envoyé à l'auteur ni à un tiers.
- **Secrets** : l'appli n'en garde aucun. Pas de mot de passe, de jeton ni de clé dans le dossier de données.

Signature du code (code signing policy) : voir [docs/POLITIQUE-SIGNATURE.md](docs/POLITIQUE-SIGNATURE.md).

Pour signaler une faille : voir [SECURITY.md](SECURITY.md).

## Limites à connaître

- **« Quitter Aria Cockpit » pendant une opération longue l'interrompt.** La carte conseille de garder l'appli ouverte,
  sans empêcher de la quitter.
- **L'exe n'est pas signé.** Windows SmartScreen peut afficher un avertissement au premier lancement. La signature par
  la SignPath Foundation est prévue ([docs/POLITIQUE-SIGNATURE.md](docs/POLITIQUE-SIGNATURE.md)) ; tant qu'elle n'est
  pas active, l'exe reste non signé.
- **Le Contrôle intelligent des applications peut bloquer l'exe.** Quand cette protection de Windows 11 est active
  (Sécurité Windows, « Contrôle des applications et du navigateur »), elle refuse un exe non signé qu'elle ne connaît
  pas, sans bouton pour passer outre : Aria Cockpit ne peut alors pas se lancer. Microsoft ne prévoit aucune exception
  application par application
  ([sa FAQ](https://support.microsoft.com/en-us/topic/what-is-smart-app-control-285ea03d-fa88-4d56-882e-6698afdb7003)).
- **L'empreinte du zip ne dit pas qui a publié le fichier.** Elle vient de GitHub, comme le fichier : elle prouve qu'il
  est arrivé intact, pas que la release est bien celle de l'auteur. Cette garantie-là repose sur le compte GitHub de
  l'auteur, sur les releases immuables (une version publiée ne change plus de fichiers et son tag ne bouge plus ; les
  versions publiées avant le 13 novembre 2026, jusqu'à la 0.26.0, ne le sont pas) et sur l'attestation de provenance que
  le workflow de release joint à chaque zip, vérifiable avec `gh attestation verify` : l'appli, elle, ne la contrôle
  pas. Si le compte de l'auteur était compromis, une version piégée pourrait quand même être proposée.
- **Plateformes non garanties.** Windows 11 en 64 bits seulement. Sur un PC ARM, l'exe peut tourner par l'émulation de
  Windows, sans garantie. Le Réglage GPU, le banc d'essai, la ventilation et la lecture en direct demandent une carte
  NVIDIA.
- **Un programme lancé sous le même compte peut lire et modifier le dossier de données.** Aria Cockpit ne garde aucun
  secret, donc rien de confidentiel n'y est exposé, mais ses réglages et ses profils y sont lisibles. C'est pour cela
  qu'elle traite ce dossier comme non fiable et que son exe est dans `Program Files`.
- **Un programme élevé fait ce qu'il veut de la machine.** La copie qui installe tourne avec les droits, depuis un
  dossier que ton profil peut modifier : décompresse le zip dans un dossier à toi, et ne lance que l'exe que tu viens de
  télécharger. L'accord de Windows reste le dernier garde-fou.
- **Après ton accord, les actions de la liste se font sans nouvelle demande** jusqu'à la fermeture de l'appli. Un
  programme qui parviendrait à se glisser dans la fenêtre pourrait les demander à sa place : changer les réglages du
  catalogue, piloter les ventilateurs, lancer les mises à jour ou le nettoyage, redémarrer sur le BIOS, retirer ou
  désactiver les tâches laissées par la 0.30. Rien au-delà.
- **Sans les droits, la lecture du PC en sait moins** : l'état des points de restauration n'est pas dit, et sur les
  portables Dell et HP la limite de charge de la batterie peut ne pas être proposée.
- **L'installation ne contrôle pas le fichier qu'elle copie.** Elle recopie l'exe que tu viens de lancer, tel quel :
  aucune empreinte n'est vérifiée (c'est la mise à jour intégrée qui contrôle le SHA-256). Les fichiers installés n'ont
  plus la marque « téléchargé depuis Internet », puisque tu as lancé l'exe et accepté l'installation.
- **Les mises à jour d'Aria Cockpit ne s'installent jamais seules.** Il faut un clic pour télécharger, un second pour
  installer. L'assistant du Réglage GPU en cours, ou le test du banc d'essai, les refuse. La relance d'une mise à jour
  ferme l'appli : la courbe de ventilation s'arrête et le pilote NVIDIA reprend la main ; elle ne repart seule que si
  « Relancer la courbe à chaque ouverture » est cochée.
- **La limite de charge de la batterie n'est écrite que sur les portables Dell et HP**, et ce réglage n'a pas été essayé
  sur un vrai portable. Pour ASUS, Lenovo et les autres, le diagnostic donne seulement une note : c'est toi qui
  l'actives chez le fabricant. Avec un mot de passe du BIOS, même Dell et HP ne sont pas réglés.
- **Un seul réglage du BIOS est écrit : cette limite de charge.** Le BIOS n'est jamais mis à jour par Aria Cockpit, qui
  le lit et explique les réglages à y faire.
- **Winget ne ferme pas les applications ouvertes.** Une application ouverte peut refuser sa mise à jour : ferme-la,
  puis réessaie.
- **Le nettoyage n'a pas de retour arrière.** Les fichiers et les caches supprimés ne passent pas par la corbeille, et
  la page Restauration ne les ramène pas : elle restaure les réglages, pas les fichiers. Un nettoyage ne crée pas de
  point de restauration Windows.
- **La corbeille ne rend pas la place tout de suite**, et un fichier qui porte plusieurs noms n'en rend pas tant qu'un
  autre nom reste. À partir de la version qui suivra la 0.33.1, la page Espace disque peut y mettre tes fichiers : elle ne
  sait pas lesquels comptent pour toi ni lesquels servent à une application, regarde l'aperçu avant d'accepter. Cela vaut
  aussi pour un doublon : une application peut avoir besoin de sa copie, à l'endroit où elle l'a mise.
- **L'espace disque ne compte que ce que ton compte peut lire.** Windows réserve certains dossiers : la page dit
  combien n'ont pas pu être lus. Les raccourcis entre dossiers (jonctions, liens symboliques) ne sont pas suivis, et un
  fichier qui porte plusieurs noms compte une fois par nom : le total peut différer un peu de la place prise que Windows
  annonce.
- **Avec le Narrateur de Windows, Entrée peut ne plus répondre après un dialogue fermé par Échap**, et une touche peut
  plus rarement se perdre. Un clic dans la page rétablit le clavier. C'est mesuré sur d'autres applis Aria, qui ont la
  même fenêtre.
- **Pas de ray tracing ni de DLSS dans le banc d'essai.** Il ne sollicite ni les cœurs de ray tracing ni, par son rendu,
  les cœurs Tensor : un jeu qui s'en sert peut révéler un réglage que le banc n'a pas vu. Ses contrôles de stabilité
  réduisent le risque sans le supprimer (voir « L'assistant guidé »).
- **Les FPS du banc ne se comparent pas à ceux de la 0.30 sur un écran plus large que le 16:9.**
- **L'appli écrit en dehors de son dossier de données** : `C:\Program Files\Aria-Cockpit`, des tâches planifiées, et
  tout ce que la section « Sécurité » liste. Chaque écriture se fait sur ton accord, avec une sauvegarde quand elle
  touche un réglage.
- **La table des cartes NVIDIA vient d'un dépôt tiers**, lue en ligne quand tu vérifies le pilote. Si la lecture échoue,
  l'appli utilise la copie qu'elle embarque, qui peut être plus ancienne.
- **Aucune télémétrie, jamais.** Aria Cockpit n'envoie rien à l'auteur ni à un tiers.

Projet personnel, sans audit de sécurité indépendant. La liste complète de ce que l'appli écrit et des adresses qu'elle
contacte est dans [docs/FICHE.md](docs/FICHE.md).

## Provenance des composants

L'exe embarque Tauri et ses dépendances Rust, Svelte, l'interface commune des applis Aria (`aria-interface`), les
polices Space Grotesk et IBM Plex Mono, et une copie de la table des cartes NVIDIA. Le détail, avec les versions, les
sources et les licences de chaque composant, est dans [LICENCES-TIERS.txt](LICENCES-TIERS.txt), joint à chaque zip.

## Compiler soi-même

Il faut Windows, Rust installé par [rustup](https://rustup.rs) (la version est dans `rust-toolchain.toml`, installée
tout seule au premier appel de `cargo`), Node.js (la version exacte est dans `.node-version`) et les Build Tools de
Visual Studio (composants VC.Tools.x86.x64 et un SDK Windows 11), car Rust doit viser MSVC. Puis, dans le dossier du
dépôt :

```powershell
rustup toolchain install
.\tools\tester.ps1
.\build.ps1
```

`tester.ps1` lance les contrôles et les tests de l'interface (svelte-check, vitest) et du Rust (rustfmt, clippy, `cargo
test`), avec l'analyse des scripts PowerShell et `cargo deny` quand ils sont installés. `build.ps1` compile l'interface,
puis l'exe, et le pose dans `.work\sortie\Aria-Cockpit.exe` : un seul fichier, qui embarque l'interface. Pour le
contrôle des dépendances Rust que fait aussi la CI (licences, failles connues), installe cargo-deny : `cargo install
cargo-deny --version 0.20.2 --locked`.

Pour faire le zip de la release à partir de `.work\sortie\`, lance ensuite `.\tools\empaqueter.ps1` : il écrit dans
`.work\release\` le zip, son fichier `.sha256`, et y joint `LICENCES-TIERS.txt`, `BUILDINFO.txt` et `fichiers.txt`.
`.\tools\version.ps1` affiche la version (celle de `Cargo.toml`), et `.\tools\nettoyer.ps1` libère la place des
compilations, après ton accord.

L'exe que tu compiles n'est pas identique, octet pour octet, à celui de la page des versions : la compilation n'est pas
reproductible. Pour compiler une version publiée, pars de son tag (`git switch --detach vX.Y.Z`) ; le fichier
`BUILDINFO.txt` de son zip dit de quel commit elle vient. Pour vérifier l'exe publié lui-même, compare l'empreinte du
zip à son fichier `.sha256` et lance `gh attestation verify`.

Le banc d'essai charge des shaders précompilés (`banc/shaders/*.cso`) : aucun compilateur n'est livré avec l'exe. Après
une modification des fichiers `.hlsl`, les scripts de `outils/` les recompilent.

## Structure

```text
appli/        l'exe Tauri (Aria-Cockpit.exe) : identité de l'appli, ses commandes, la version console, la reprise de la 0.30
pc/           ce qu'Aria Cockpit sait du PC : inventaire, diagnostic, fiche, NVML et NVAPI, lecture seule
reglages/     la seule crate qui modifie le PC : réglages, sauvegardes, assistant GPU, ventilation, nettoyage, winget
disque/       ce qui prend la place sur les disques : dossiers, tailles, arborescence, lecture seule
banc/         le banc d'essai : rendu Direct3D 12, contrôles de calcul et de mémoire (CUDA), shaders précompilés
interface/    l'interface en Svelte 5 et TypeScript (pages, composants)
config/       tables BIOS par marque (bios/) et table des cartes NVIDIA (gpus/)
tools/        contrôles, version, zip de release, protection du dépôt
outils/       scripts qui précompilent les shaders du banc
docs/         logo, fiche du projet, contrat, guide, recette, décisions, notes de version
build.ps1     construction de l'exe
```

Le dépôt est un espace de travail Cargo (`Cargo.toml`) : `appli` dépend de `pc`, de `disque`, de `reglages` et de
`banc` ; `reglages` dépend de `pc`. Les règles communes à toutes les applis Aria (données, réseau, installation, mises à
jour, interface) sont dans [docs/CONTRAT.md](docs/CONTRAT.md), et le guide commun (installer, mettre à jour, revenir en
arrière, désinstaller) dans [docs/GUIDE.md](docs/GUIDE.md). Le socle partagé qui les tient (crate `aria-coeur` et paquet
`aria-interface`) vient du dépôt [Aria-Modele](https://github.com/ZedjeK/Aria-Modele), à la version épinglée dans
`appli/Cargo.toml` et `interface/package.json`.

Les guides BIOS (`config/bios/*.json`) sont intégrés à l'exe. Pour corriger un chemin sans recompiler, crée un dossier
`bios` à côté de l'exe installé (dans `Program Files`, donc avec les droits administrateur) et places-y le fichier
modifié, avec le même nom : il remplace alors la version intégrée.

## Licence

MIT : voir [LICENSE](LICENSE). Les composants embarqués gardent leur propre licence : voir
[LICENCES-TIERS.txt](LICENCES-TIERS.txt).

## Crédits

- Développé par Jérémy Zemani. Anciennement Aria (versions 0.13 et 0.14) et PC-Tune (jusqu'à la 0.12).
- Code d'Aria Cockpit sous licence MIT (`LICENSE`). Les bibliothèques intégrées à l'exe (crates Rust, paquets npm,
  polices, données) sont listées avec leurs sources et leurs licences dans `LICENCES-TIERS.txt`, joint à chaque zip.
- Application et fenêtre : [Tauri 2](https://tauri.app) (MIT ou Apache-2.0) et WebView2, le moteur d'affichage de Windows.
  Interface : [Svelte 5](https://svelte.dev) (MIT), et `aria-interface`, l'interface commune des applis Aria, du dépôt
  [Aria-Modele](https://github.com/ZedjeK/Aria-Modele) (MIT). Les appels à Windows passent par la crate
  [windows](https://github.com/microsoft/windows-rs) de Microsoft (MIT ou Apache-2.0), avec `winreg`, `wmi`, `roxmltree`,
  `serde` et `time`.
- Polices [Space Grotesk](https://github.com/floriankarsten/space-grotesk) et [IBM Plex Mono](https://github.com/IBM/plex),
  communes aux applis Aria, sous licence SIL Open Font License 1.1.
- Banc d'essai : Direct3D 12 par la crate `windows` de Microsoft ; shaders précompilés avec le
  [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler) de Microsoft ; calculs sur les cœurs
  Tensor par l'API CUDA du pilote NVIDIA (`nvcuda.dll`).
- Identifiants des fonctions et réglages NVIDIA : [SDK NVAPI](https://github.com/NVIDIA/nvapi) (MIT).
- Télémétrie et réglage GPU : [NVML](https://docs.nvidia.com/deploy/nvml-api/), dont les signatures suivent `nvml.h`.
- Table des modèles de cartes NVIDIA : [ZenitH-AT/nvidia-data](https://github.com/ZenitH-AT/nvidia-data) (domaine
  public). Copie intégrée dans `config/gpus/nvidia-gpu-data.json`, mise à jour en ligne quand tu vérifies le pilote, si
  possible.
- Recommandations G-SYNC : [Blur Busters, G-SYNC 101](https://www.blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/14/).
- Réglages de confidentialité : documentation Microsoft (Policy CSP et « Manage connections from Windows operating
  system components to Microsoft services »).
- Limite de charge : interfaces WMI du BIOS publiées par Dell (Endpoint-Management-Script-Library) et HP (HP Client
  Management).
