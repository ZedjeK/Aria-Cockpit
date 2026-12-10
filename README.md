<p align="center">
  <img src="docs/logo.png" width="160" alt="Logo d'Aria Cockpit : un A néon glitché avec un compteur orange">
</p>

<h1 align="center">Aria Cockpit</h1>

<p align="center">
  Le tableau de bord de ton PC de jeu : il analyse le matériel, surveille ta carte graphique en direct<br>
  et te propose les bons réglages Windows, NVIDIA et confidentialité, jusqu'à l'undervolt guidé.<br>
  Rien n'est modifié sans ton accord, tout se restaure. Rien à installer.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Télécharger la dernière version</b></a> · v0.29 · Windows 11 x64 · carte NVIDIA conseillée
</p>

## Ce qu'il fait

| Page | Ce que ça fait |
| --- | --- |
| **Mon PC** | Un cockpit : composants détectés de part et d'autre (et la batterie sur un portable : charge, secteur, santé, cycles, limite de charge), jauge de conformité au centre. Diagnostic complet, guide BIOS selon la marque de la carte mère, fiche PC en HTML |
| **Télémétrie GPU** | Sur Mon PC, la carte NVIDIA en direct : température, charge, mémoire vidéo, fréquence, consommation, ventilateur. Une lecture par seconde, seulement quand la page est affichée |
| **Analyse de performance** | Tu joues, Aria Cockpit enregistre (le chrono ne démarre que quand ton jeu tourne vraiment), puis il dit ce qui limite : température, puissance, processeur, mémoire vidéo, limiteur d'images. Il repère aussi un plantage du pilote ou du jeu, et compare avec l'analyse précédente |
| **Optimisation** | Windows, limite de charge de la batterie (portables Dell, HP, ASUS, Lenovo), NVIDIA, confidentialité, programmes au démarrage, applications préinstallées, une catégorie par entrée du menu de gauche : valeur actuelle → valeur proposée, liste à cocher, puis résultat |
| **Réglage GPU** | Limite de puissance, plafond et décalages de fréquence par l'interface officielle du pilote NVIDIA. Un assistant guidé (Équilibre, puis Économie ou Performance) cherche le meilleur réglage palier par palier, sur le banc d'essai Aria, avec des contrôles de calcul et de mémoire vidéo ; courbe de ventilation ; un garde-fou signale les plantages du pilote |
| **Banc d'essai Aria** | Une scène 3D maison (Direct3D 12) en 1080p, 1440p ou 4K, de Faible à Ultra : FPS, 1 % les plus bas, saccades, et des images de contrôle vérifiées au pixel près pour repérer un réglage instable même sans plantage |
| **Mises à jour** | Windows Update, applications (winget), pilote NVIDIA et BIOS. Au lancement, Aria Cockpit te prévient aussi quand une nouvelle version est publiée |
| **Nettoyage** | Espace récupérable par élément, suppression après confirmation |
| **Restauration** | Choix d'une sauvegarde, puis retour aux valeurs enregistrées (lui-même annulable) |
| **Rapports** | Tous les rapports (réglages, restaurations, mises à jour, nettoyages, fiches PC) avec leur bilan et un aperçu |
| **Paramètres** | Ce qui règle Aria Cockpit elle-même : démarrage avec Windows, ce que fait la croix de la fenêtre, dossier des données et durées de conservation |

**Rien n'est modifié sans ton accord.** Chaque changement est récapitulé avant d'être appliqué. Aria Cockpit sauvegarde
d'abord les valeurs d'origine et crée un point de restauration Windows : tout se restaure en quelques clics. Le BIOS
n'est jamais mis à jour ; le seul réglage qu'Aria Cockpit peut y écrire est la limite de charge de la batterie des
portables Dell et HP, quand tu l'appliques et le confirmes.

## Installation

1. Télécharge l'un des deux zips dans les [Releases](../../releases) et décompresse-le où tu veux :

   | Fichier | Pour qui |
   |---|---|
   | `Aria-Cockpit-<version>-autonome.zip` | Tout le monde : rien à installer (≈ 247 Mo une fois décompressé) |
   | `Aria-Cockpit-<version>-leger.zip` | PC qui ont déjà le [runtime .NET 10 Desktop](https://dotnet.microsoft.com/download/dotnet/10.0) (≈ 11 Mo) |

   Le zip contient `Aria-Cockpit.exe` et `Aria-Bench.exe`, le banc d'essai : garde-les dans le même dossier.
   Décompresse **d'abord** le zip (clic droit, « Extraire tout ») : lancer l'exe depuis l'aperçu du zip dans l'Explorateur ne sort que l'exe, sans le banc d'essai.

2. Lance `Aria-Cockpit.exe`. L'exe n'est pas signé : si Windows SmartScreen affiche « Windows a protégé votre
   ordinateur », clique sur « Informations complémentaires » puis « Exécuter quand même ». Le code source complet est
   dans ce dépôt.

3. Aria propose alors de **s'installer** (voir ci-dessous). Tu peux aussi la lancer sans installer : l'exe reste
   portable, là où tu l'as décompressé.

### Installer Aria Cockpit depuis l'exe

Lancé hors de son dossier (zip décompressé dans Téléchargements, sur le Bureau, sur une clé USB), l'exe ouvre une
fenêtre avant tout le reste :

- **Installer** copie `Aria-Cockpit.exe` et `Aria-Bench.exe`, avec les deux fichiers de licence, dans
  `C:\Program Files\Aria-Cockpit`, puis relance Aria depuis là. La version déjà installée, s'il y en a une, est gardée
  de côté dans `versions\`, à côté du programme. Les mises à jour d'Aria se font ensuite à cet endroit. Tes réglages
  et tes sauvegardes restent dans `%USERPROFILE%\.Aria-Cockpit`.
- **Créer un raccourci sur le Bureau** : case décochée d'office. Le raccourci est sur ton Bureau (jamais le Bureau
  public) et pointe vers l'exe installé : il ne change pas d'une version à l'autre. S'il existe déjà, la case propose
  de le mettre à jour.
- **Lancer sans installer** : Aria se lance depuis l'exe où tu l'as mis, sans rien copier. La case « Ne plus me proposer
  l'installation » coupe la proposition (elle se remet dans Paramètres). L'argument `--portable` la saute aussi, pour un
  seul lancement.

Pourquoi ce dossier : Aria tourne avec les droits administrateur, et seuls les administrateurs modifient
`Program Files`. Avant de copier, Aria vérifie les droits du dossier et **refuse de s'installer** s'il est plus ouvert.
Jusqu'à la 0.30.0, elle se rangeait dans `%USERPROFILE%\.Aria-Cockpit\programme` : au premier lancement depuis cet
ancien dossier, elle propose de s'installer au nouveau, puis retire l'ancien. Si `Aria-Bench.exe` n'est pas à côté de l'exe, la fenêtre le signale : l'assistant de
Réglage GPU en a besoin pour mesurer.
Aria Cockpit demande les **droits administrateur** : il en a besoin pour lire et modifier les réglages du système.
Lance-le depuis ta propre session (si un autre compte administrateur valide l'élévation, les réglages personnels
comme la souris ou le Mode Jeu s'appliqueraient à ce compte-là). Une seule fenêtre à la fois : le relancer ramène au
premier plan celle qui est déjà ouverte (ou la remplace, si l'exe lancé est plus récent : voir « Mettre Aria Cockpit à
jour »).

### Icône de la zone de notification

Tant qu'Aria Cockpit tourne, son icône est à côté de l'horloge (dans le petit chevron « ^ » tant que tu ne l'as pas
épinglée). Elle dit d'un coup d'œil ce qu'Aria a d'actif sur ta machine :

| Icône | Ce que ça veut dire |
| --- | --- |
| Délavée | Rien d'actif : carte au réglage d'usine, ventilateurs au pilote |
| Normale | Ton profil GPU est en place, ou une courbe de ventilation tourne |
| Pastille orange | Ton profil GPU est enregistré, mais la carte ne l'a plus (pilote rechargé, mis à jour ou planté) |
| Pastille cyan | Aria pilote les ventilateurs |
| Pastille bleue | Une mise à jour d'Aria Cockpit est disponible |

Une seule pastille à la fois, par ordre de priorité : orange, puis cyan, puis bleue.

L'état du profil est **relu sur la carte** toutes les 5 secondes (limite de puissance et décalages) : l'icône dit ce
que la carte répond, pas ce qu'Aria croit avoir posé. Le plafond de fréquence n'est pas relisible par le pilote, il ne
compte donc pas dans cette vérification.

- **Infobulle** : l'état en une ligne, avec la température du GPU et la vitesse des ventilateurs.
- **Clic gauche** : rouvre la fenêtre. **Clic droit** : un menu en blocs. Ouvrir ; « État », avec la mise à jour
  disponible et « Voir la mise à jour » quand il y en a une ; « Agir sans ouvrir », les actions ci-dessous ; « Aller à »
  Réglage GPU, Mises à jour, Rapports ou Paramètres ; démarrer avec Windows ; quitter.
- **Ventilateurs** (menu) : lance un préréglage, une de tes courbes enregistrées ou la dernière courbe personnalisée,
  ou rend la main au pilote, sans ouvrir la fenêtre. Le choix en place est marqué d'un « ● ». Ici, pas de fenêtre de
  confirmation : la courbe démarre tout de suite, et la page Réglage GPU reprend le même choix à son prochain affichage.
- **Profil GPU** (menu) : pose un de tes profils enregistrés pour cette carte, ou revient au réglage d'usine (après
  confirmation, car la tâche de démarrage est supprimée). « Garder au démarrage » reste tel qu'il est : un profil posé
  d'ici est réappliqué à l'ouverture de session seulement si le réglage en place l'était déjà. Un profil enregistré
  avec un autre pilote est signalé, et demande confirmation. C'est aussi le moyen de reposer un profil perdu (pastille
  orange).
- Le résultat de chaque action arrive par une notification Windows. Une seule action à la fois, et aucune pendant que
  l'assistant de Réglage GPU fait ses mesures.
- **Fermer la fenêtre** (réglage d'origine, modifiable dans Paramètres) range Aria dans son icône tant qu'elle a quelque chose d'actif : profil GPU en place (ou
  perdu), courbe de ventilation en cours, ou opération en cours (application de réglages, restauration, nettoyage,
  installation de mises à jour, assistant, analyse de performance). Une notification dit pourquoi elle reste. S'il n'y
  a rien d'actif, la croix arrête Aria, comme avant.
- **« Quitter Aria Cockpit »**, dans le menu de l'icône, l'arrête pour de bon : la courbe de ventilation rend la main
  au pilote. Ton profil GPU, lui, reste sur la carte. Si une opération est en cours, Aria demande confirmation.
- Fenêtre rangée, la page affichée est mise de côté : plus de télémétrie ni d'animation, seulement le relevé de
  l'icône.

#### Démarrer avec Windows

Dans la page Paramètres ou dans le menu de l'icône, **« Démarrer avec Windows »** lance Aria Cockpit à
chaque ouverture de session, directement rangée dans son icône : pas de fenêtre, pas d'analyse du matériel tant que tu
ne l'ouvres pas.

- **Comment** : une tâche planifiée, « Aria Cockpit\Zone de notification », lance Aria avec les droits administrateur,
  sans fenêtre de confirmation, 20 secondes après l'ouverture de session. Comme les autres tâches d'Aria, elle lance la
  copie rangée dans `C:\Program Files\Aria Cockpit`, que seuls les administrateurs peuvent modifier, jamais l'exe
  dézippé. Elle n'a pas de durée maximale et tourne aussi sur batterie. Désactiver l'option supprime la tâche.
- **Courbe de ventilation** : avec cette option, Aria relance au lancement la courbe qui tournait quand elle s'est
  arrêtée (fermeture, fin de session, plantage). Si tu avais rendu la main au pilote, rien n'est relancé. Une
  notification dit ce qui a été relancé, ou pourquoi ça n'a pas pu l'être.
- **Profil GPU** : rien ne change, il reste réappliqué par sa propre tâche (« Garder au démarrage », page Réglage GPU).
  L'icône vérifie ensuite qu'il est bien sur la carte.
- À l'ouverture de session, Aria attend que le pilote NVIDIA réponde (une minute au plus) avant de lire la carte.

#### Mettre Aria Cockpit à jour

Aria restant dans son icône, lancer l'exe d'une **version plus récente** suffit : l'ancienne s'arrête et laisse la
place, la nouvelle met à jour la copie de `Program Files` et relance la courbe de ventilation si « Démarrer avec
Windows » est activé. L'ancienne ne cède pas au milieu d'une opération : la nouvelle te demande alors de la quitter
d'abord. Lancer une version **plus ancienne** que celle qui tourne ne remplace rien : un message le dit. Les versions
jusqu'à la 0.24 ne savent pas céder la place : ferme-les avant de lancer la nouvelle.

### Diagnostic (lecture seule)

Branchement des écrans (carte graphique ou carte mère), câble et fréquence, HDR, lien PCIe et Resizable BAR de la
carte NVIDIA, mémoire (canal, vitesse, profil XMP/EXPO), P-cores et E-cores, microcode Intel 13e et 14e génération,
mode de démarrage, Secure Boot et TPM, âge du BIOS et du pilote graphique, santé et espace libre des disques,
réseau, pare-feu Windows (profils domaine, privé et public), date du dernier correctif Windows (alerte au-delà de
45 jours), programmes au démarrage (désactivables et toujours gardés comptés à part, conseil à partir de 5
désactivables), protection du système, redémarrage en attente, batterie et sa limite de charge, G-SYNC (disponible mais
désactivé), conseil DLSS au modèle près, limite de puissance de la carte comparée à sa valeur d'usine (une carte
bridée par NVIDIA App ou Afterburner est signalée), et overclock de NVIDIA App (réglage automatique, scan en
arrière-plan, courbe enregistrée).

La carte NVIDIA est reconnue grâce à une table de 96 modèles GeForce, de la GTX 750 (Maxwell) aux RTX 50 (Blackwell),
bureau et portable (`config/gpus/geforce.json`) : architecture, type de mémoire (GDDR5 à GDDR7) et niveau de DLSS
s'affichent dans le cockpit. Fréquences et puissances ne sont pas dans la table : elles varient d'un fabricant à
l'autre et sont lues en direct sur la carte.

Les corrections qui se font dans le BIOS sont expliquées pas à pas pour ASUS, MSI, Gigabyte et ASRock (plus un guide
générique), avec un bouton pour redémarrer directement dans le BIOS.

### Télémétrie et analyse de performance

Les mesures viennent de NVML (`nvml.dll`, installé avec le pilote NVIDIA,
[documentation officielle](https://docs.nvidia.com/deploy/nvml-api/)), en lecture seule. L'analyse dure 5 minutes de
jeu : Aria Cockpit attend de voir ton jeu en action (5 secondes d'affilée, carte chargée), puis relève chaque seconde
les mesures du GPU, la raison officielle de chaque baisse de fréquence et la charge du processeur, cœur par cœur. Le
rapport donne un verdict et un « Que faire ? » pour chaque constat. Le bouton « Relancer » affiche les chiffres de
l'analyse précédente pour comparer. Les artefacts visuels et les saccades ne sont pas détectables de cette façon :
pour eux, tes yeux restent le meilleur juge.

## Optimisation

Les catégories sont listées dans un menu à gauche, toujours dans le même ordre (Windows, Batterie, NVIDIA,
Confidentialité, Démarrage, Applications), avec le nombre de lignes cochées ; seules celles qui ont quelque chose à
changer apparaissent. La page Restauration présente les réglages d'une sauvegarde de la même façon.

### Batterie (portables)

Une batterie lithium-ion qui reste chargée à 100 %, surtout au chaud, perd sa capacité bien plus vite : c'est le cas
d'un portable de jeu branché en permanence. Windows n'a pas d'interface commune pour limiter la charge, chaque fabricant
a la sienne. Aria Cockpit règle lui-même la limite quand le portable expose celle de son fabricant, avec sauvegarde et
restauration comme les autres réglages :

| Fabricant | Proposé | Comment | Coché |
|---|---|---|---|
| **Dell** (et Alienware si le BIOS l'expose) | Arrêt à 80 %, reprise sous 50 % | Interface WMI intégrée au BIOS (modèles pro depuis 2018), écrite dans le BIOS | oui |
| **HP** | « Maximize My Battery Health » | Interface WMI officielle du BIOS, réglage « Battery Health Manager » (BIOS depuis fin 2018) ; libellés lus dans le BIOS | oui |
| **ASUS** (ROG, TUF, Zenbook…) | Arrêt à 80 % | Pilote ACPI d'ASUS (ATKACPI), méthode de G-Helper, **expérimental** ; réappliquée à chaque ouverture de session (le BIOS remet 100 % au démarrage), et notée pour MyASUS | non |
| **Lenovo** (Legion, LOQ, IdeaPad, Yoga) | Mode conservation (plafond fixé par Lenovo selon le modèle) | Pilote Lenovo Energy Management, méthode de Lenovo Legion Toolkit, **expérimental** ; réappliqué à l'ouverture de session | non |

ASUS et Lenovo ne documentent pas ces interfaces : elles sont marquées « EXPÉRIMENTAL » et décochées. La tâche
planifiée « Aria Cockpit\Limite de charge » les réapplique 20 secondes après l'ouverture de session, sans fenêtre ; elle
est supprimée dès que la charge complète est remise. Avec un mot de passe administrateur du BIOS (Dell, HP), le réglage
n'est pas proposé.

Ailleurs, le diagnostic dit où régler la limite : Lenovo Vantage pour les ThinkPad, Acer Care Center, AcerSense ou
NitroSense, MSI Center (« Battery Master »), l'application Surface, ou à défaut le logiciel du fabricant ou le BIOS.
Acer n'expose pas d'interface utilisable depuis Windows, et MSI demanderait d'écrire directement dans le contrôleur
embarqué par un pilote noyau que Windows signale comme dangereux : Aria ne le fait pas.

### Windows

Fréquence maximale de chaque écran, plan d'alimentation adapté (Performances élevées avec état minimal du processeur
à 20 % sur un PC fixe), Mode Jeu, planification GPU accélérée, optimisations des jeux en mode fenêtré, taux de
rafraîchissement variable, enregistrement en arrière-plan de la Xbox Game Bar, accélération de la souris et, en option
de confort, animations de Windows.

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

Aria Cockpit parle au pilote via NVAPI (`nvapi64.dll`, installé avec le pilote), avec les seuls identifiants publiés par
NVIDIA dans le [SDK NVAPI](https://github.com/NVIDIA/nvapi) (licence MIT). Les réglages modifiés sont ceux du profil
global (« Paramètres globaux » de l'application NVIDIA) ; les profils propres à chaque jeu restent prioritaires.

| Réglage | Proposé | Condition |
|---|---|---|
| G-SYNC | Plein écran seulement, **seulement s'il est désactivé** (un G-SYNC déjà actif, en plein écran seul ou aussi en fenêtré, est laissé tel quel) | écran principal NVIDIA qui permet G-SYNC ou G-SYNC Compatible (FreeSync) ; décoché d'office |
| Mode faible latence | Une image en attente (l'application NVIDIA peut continuer d'afficher « Désactivé » pour son mode de faible latence : Aria règle le nombre d'images en attente, pas cet interrupteur) | toujours |
| Synchronisation verticale | Activée par le pilote | G-SYNC actif sur l'écran principal |
| Nombre d'images par seconde maximal | Fréquence max − 3 (ex. 141 à 144 Hz) | G-SYNC actif sur l'écran principal |
| Fréquence préférée | La plus élevée disponible | toujours |
| Taille du cache des shaders | Illimité | toujours |
| Gestion de l'alimentation | Retour à « Normal » | seulement si « Performances maximales » |
| Processeur graphique préféré | Processeur NVIDIA (décoché, autonomie réduite) | portable à deux puces graphiques |
| Plage dynamique (par écran) | Complète (0-255) | écran NVIDIA en plage limitée, RGB, sans HDR |

Un réglage jamais modifié s'affiche « (par défaut) » ; le restaurer remet la valeur d'usine du pilote. Le réglage
« G-SYNC » est celui que NVIDIA publie dans son SDK (`VRR_MODE`, « Enable G-SYNC globally » : désactivé, plein écran
seulement, plein écran et fenêtré). Essayé à la main sur une RTX 4080 SUPER, hors jeu : la valeur « désactivé » fait quitter
le mode VRR à l'écran en moins d'une demi-seconde, et la remise de la valeur d'origine le rétablit. Il est décoché
d'office, car couper G-SYNC est parfois voulu (fréquence fixe pour le jeu compétitif). Une fois G-SYNC rallumé, il faut
relancer l'analyse : la synchronisation verticale et la limite d'images ne sont proposées que sur un écran G-SYNC actif. Si
le réglage est déjà sur un mode actif et que G-SYNC reste éteint, c'est l'application NVIDIA (Système → Écrans) qui le
coupe : le diagnostic l'indique. Ferme le Panneau de
configuration NVIDIA avant d'appliquer : un clic sur « Appliquer » de sa part pourrait remettre ses anciennes valeurs.

### Confidentialité

Réglages officiels (Policy CSP Microsoft, valables sur Windows 11 Pro) ou options écrites par les Paramètres eux-mêmes.
Trois réglages (écrans de configuration, rappels de compte, installation automatique d'applications) écrivent des options
que Microsoft ne documente pas : leurs noms viennent de guides de la communauté, et leur effet n'a pas été mesuré par Aria.
Couper des services n'apporte aucun gain de performances mesurable : l'intérêt est la vie privée et la réduction de la
surface d'attaque.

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
  - application Copilot (désinstallée pour le compte ; la stratégie « Désactiver Copilot » ne concerne plus la nouvelle
    application ; la restauration ouvre le Microsoft Store) ;
  - services Xbox Live (seulement sans application Xbox ni Game Pass) ;
  - géolocalisation (PC fixe) ;
  - échange de mises à jour avec d'autres PC (Optimisation de la distribution, mode « serveurs seulement ») : par
    défaut, Windows n'échange qu'avec les PC de ton réseau local.
- **Laissé de côté** : l'apprentissage automatique de la saisie et de l'écriture manuscrite. Sa stratégie officielle
  supprime les mots déjà appris, et la Restauration ne les ramènerait pas.
- **Jamais touchés** : Windows Search, SysMain, Windows Update, Defender, BITS, audio, Bluetooth, réseau, service des
  accessoires Xbox (manettes).
- **Widgets** : non gérés. Leur stratégie officielle (`HKLM\SOFTWARE\Policies\Microsoft\Dsh`) est verrouillée par Windows,
  même pour un administrateur. Pour masquer le bouton : Paramètres → Personnalisation → Barre des tâches → Widgets.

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
LinkedIn, Mobile connecté, Microsoft 365 Copilot… ; **Assistance rapide** (prise de contrôle à distance, très utilisée par
les arnaques au faux support technique) ; les applications abandonnées que gardent les anciennes installations (Films et
TV, Courrier et Calendrier, Contacts, Skype) ; et les applis tierces installées en promotion sur les PC neufs (Spotify,
Disney+, Netflix, Prime Video, TikTok, Candy Crush, Facebook, Instagram, WhatsApp). Seules celles réellement installées apparaissent, toutes décochées.
La désinstallation ne concerne que ton compte ; la restauration ouvre la page de l'application dans le Microsoft Store.
Xbox, Game Bar, le Store et les outils du quotidien (Photos, Calculatrice, Bloc-notes, Terminal, Magnétophone…) restent
hors liste.

## Réglage GPU

Par NVML, l'interface officielle du pilote NVIDIA. Le pilote garde la main sur la tension : ces réglages ne peuvent
pas dépasser les limites de sécurité de la carte. Au pire, un jeu ou le pilote plante (écran noir quelques secondes).

| Réglage | Ce qu'il fait | Bornes d'Aria Cockpit |
|---|---|---|
| Limite de puissance | Plafond de consommation de la carte | plage de la carte |
| Plafond de fréquence | La carte ne dépasse plus cette fréquence et redescend normalement au repos | de 1 200 MHz au maximum de la carte |
| Décalage GPU | Décale la courbe fréquence/tension : plus de MHz à tension égale | ± 300 MHz |
| Décalage mémoire | Fréquence de la mémoire vidéo | − 500 à + 1 500 MHz |

**Selon la carte** : le plafond de fréquence n'existe qu'à partir de Turing (GTX 16, RTX 20) ; sur une GTX 900 ou 10,
Équilibre cale la limite de puissance sur la consommation mesurée et Économie baisse cette limite. Sur beaucoup de
portables, la limite de puissance est verrouillée par le fabricant : le curseur est alors désactivé, avec la raison.

**Undervolt** = décalage GPU positif + plafond à la fréquence haute habituelle en jeu : même fréquence, donc mêmes FPS,
atteinte avec moins de tension, donc moins de watts, de chaleur et de bruit.

- **Essayer** : le réglage s'efface au prochain redémarrage.
- **Garder au démarrage** : la tâche planifiée « Aria Cockpit\Profil GPU » le réapplique à chaque ouverture de session
  (Aria Cockpit en mode silencieux, droits administrateur, sans fenêtre).
- **Revenir d'origine** : remet la carte à ses **valeurs d'usine** (limite de puissance par défaut lue sur la carte, sans
  plafond ni décalage) et supprime la tâche. Une limite posée avant par un autre outil (NVIDIA App, Afterburner) ne
  compte pas comme origine ; elle reste dans la sauvegarde « Avant réglage GPU », que la page Restauration peut remettre.
- **Réglage d'Équilibre** : remet le résultat d'Équilibre dans les curseurs (Appliquer le pose ensuite). À la fin
  d'Économie ou de Performance, « Revenir à Équilibre » le pose directement, même après un redémarrage entre les deux.
- **Mes profils** : enregistre le réglage des curseurs sous un nom (« Jeu », « Silence »…), ou un résultat de l'assistant
  avec « Enregistrer comme profil » (nom proposé « Équilibre du 30/10 », avec ses FPS au banc et sa validation).
  « Appliquer » pose le profil sur la carte, après la confirmation habituelle (avant → après), sans changer « Garder au
  démarrage ». « Modifier » l'affiche dans les curseurs sans rien poser, pour le retoucher. Le profil que la carte a en
  ce moment porte le repère « EN PLACE », et son nom s'affiche dans le bloc « En place ». Le résultat de chaque clic
  s'affiche sur la ligne du profil. Seuls les profils de la carte en place sont listés, et un profil enregistré sous un
  autre pilote est signalé : à revalider.
- **Garde-fou** : si Windows note un plantage du pilote NVIDIA depuis le réglage, un bandeau rouge le signale, avec les
  incidents regroupés par nature (pour un seul problème, le pilote écrit souvent 5 à 7 lignes dans la même seconde). Un
  accès mémoire invalide (l'« illegal memory access » d'une IA locale sous CUDA) vient le plus souvent d'un cœur qui
  calcule faux, pas de la mémoire : le conseil est de revenir d'origine, puis de refaire l'assistant avec le banc d'essai.
- **Incidents commentés et rapport à envoyer** : la carte « Incidents du pilote » liste ceux des 30 derniers jours
  (les 5 plus récents d'emblée), avec leurs lignes brutes du journal. Le journal de Windows ne dit pas ce que tu faisais :
  un champ « Ce que je faisais » le note pour chaque incident (jeu, IA locale, repos…), enregistré dans
  `incidents-notes.json`. « Copier le rapport » met dans le presse-papiers un rapport en Markdown, prêt à coller dans une
  IA ou dans un message : carte, pilote, réglage en place et valeurs d'usine, résultat d'Équilibre, profils, historique
  des réglages (sans les répétitions, les 40 derniers), puis chaque incident avec le réglage en place à ce moment-là, ton
  commentaire et ses lignes. « Enregistrer le rapport » l'écrit dans `Rapports\incidents_<date>.md`. Le rapport ne
  contient ni le nom du PC, ni celui de l'utilisateur, ni le numéro de la carte.

### Ventilateur

Une courbe de ventilation remplace celle du pilote : vitesse selon la température du GPU, par les fonctions officielles
de NVML (cartes Maxwell, GTX 900, et plus récentes).

- **Préréglages** Silencieux, Équilibré et Refroidissement max, ou une courbe **personnalisée** (2 à 6 points
  température → vitesse ; modifier un point d'un préréglage le rend personnalisé). Rien n'est appliqué sans confirmation.
- **Sous le premier point, le pilote garde la main** : les ventilateurs peuvent toujours s'arrêter au repos. Entre les
  points, la vitesse suit la température : elle monte aussitôt, et ne redescend que 3 °C plus bas, de 2 % par seconde au
  plus, pour éviter le va-et-vient. La vitesse ne descend jamais sous le minimum que la carte accepte (souvent 30 %).
- **Mes courbes** : enregistre les points affichés sous un nom (« Nuit », « Jeu »…). « Appliquer » fait tourner la
  courbe, après confirmation ; « Modifier » l'affiche dans « Personnalisée » sans rien poser, pour en changer les points.
  La courbe qui tourne porte le repère « EN PLACE » (même nom et mêmes points : une courbe retouchée sans être
  réenregistrée ne l'a plus), et le résultat de chaque clic s'affiche sur sa ligne. Les courbes valent pour toutes les
  cartes (`ventilateur-profils.json`).
- **Sécurités** : plein régime à 85 °C et plus, quelle que soit la courbe ; si la température devient illisible, le
  pilote reprend la main ; si le pilote refuse une vitesse, la courbe s'arrête et lui rend la main.
- **Tant qu'Aria Cockpit est ouvert** : NVML passe les ventilateurs en manuel, c'est donc Aria qui suit la température,
  une fois par seconde, quelle que soit la page affichée, y compris fenêtre fermée : tant qu'une courbe tourne, la croix
  range Aria dans son icône de la zone de notification au lieu de l'arrêter. « Rendre la main au pilote », choisir
  « Automatique » ou quitter Aria (menu de son icône) remet le réglage de NVIDIA. Avec « Démarrer avec Windows », la
  courbe qui tournait à l'arrêt d'Aria repart à son lancement suivant. Si Aria s'arrête brutalement, les ventilateurs gardent leur dernière vitesse jusqu'au
  lancement suivant, qui rend la main au pilote et le signale (le pilote bride de lui-même une carte qui chauffe trop).
- **Un seul pilote à la fois** : si les ventilateurs sont déjà en manuel (MSI Afterburner, logiciel du fabricant…),
  la confirmation le signale ; fermez l'autre outil, sinon les deux se contredisent.
- La courbe tourne aussi pendant les mesures de l'assistant : choisissez « Automatique » avant Équilibre pour des
  mesures comparables aux précédentes.

### L'assistant guidé : Équilibre, puis Économie ou Performance

**Contrôle avant mesure.** Avant chaque mode, Aria lit (sans rien y écrire) la base de réglages de NVIDIA App. Si son
overclock est actif, il se superposerait aux paliers : l'assistant s'arrête, explique où le désactiver, propose d'ouvrir
NVIDIA App, puis de vérifier à nouveau (ou de continuer quand même, à tes risques). NVIDIA ne publie aucune interface
pour le couper : c'est toi qui le fais. Une limite de puissance posée par un autre outil est aussi signalée : Aria pose
ses propres valeurs pendant les mesures, mais l'outil la reposera au démarrage tant qu'il n'est pas remis par défaut.
Aria regarde aussi qui occupe la mémoire vidéo : un programme qui en garde plus de 1 Go (un LLM chargé, un jeu resté
ouvert) arrête l'assistant de la même façon, avec son nom et sa taille. Il réduirait le test mémoire, fausserait les
mesures s'il travaille, et un réglage en cours d'essai pourrait le faire planter. Ferme-le, puis vérifie à nouveau.

**Mesure faussée = mesure refaite.** Hors du premier plan, le pilote bride le banc (souvent à 30 FPS) : la carte
tourne au ralenti, et tout ce qui en découle (plafond d'Équilibre, paliers, validation) serait faux. Le banc reprend
le premier plan pendant sa chauffe, garde l'écran allumé, et note dans son journal le temps passé en arrière-plan. Au-delà
de quelques secondes (2 % de la mesure), ou si ses FPS restent collés à une limite en 4K alors que la carte n'est pas
chargée à 90 %, l'assistant ne juge rien et propose de recommencer la même mesure.

Chaque mesure se fait **sur le banc d'essai Aria**, et seulement sur lui : même scène, même définition et mêmes
contrôles d'un palier à l'autre et d'un mode à l'autre, donc des FPS qui se comparent et des verdicts qui ne dépendent
pas de tes yeux. (Jusqu'à la 0.19, l'assistant pouvait aussi mesurer dans ton jeu ; un Équilibre mesuré ainsi doit être
refait au banc pour débloquer Économie et Performance. Sans `Aria-Bench.exe` à côté d'Aria Cockpit, l'assistant reste
grisé.) Pour vérifier un réglage dans ton vrai jeu, « Analyser les performances » (Mon PC) reste là.

| | Banc d'essai Aria |
|---|---|
| Déroulé | Le banc s'ouvre en plein écran (Ultra, à la définition de ton écran) pendant le palier, puis se ferme seul |
| Verdict (Équilibre, Performance, validation) | **Automatique** : image ou calcul faux, donnée relue fausse, ou plantage du pilote → pas plus fin ; sinon le palier tient et le suivant s'enchaîne |
| Contrôles de stabilité | Avant le rendu de chaque palier : 1 min de calcul vérifié à pleine puissance, puis 2 min de banc ; un palier mémoire est jugé par 2 min de test mémoire, sans banc |
| Mesures comparées | Fréquence, watts, température et **FPS** |

Économie garde ta décision à chaque palier (la fluidité acceptable, c'est toi qui la juges), avec la perte de FPS mesurée par le banc.

**Pourquoi des contrôles en plus du rendu 3D.** Un jeu ne sollicite ni le cœur ni la mémoire comme une IA locale ou un
rendu de calcul. Sur la tour de l'auteur, le réglage d'Équilibre validé au banc 3D a donné 17 130 résultats faux en une
minute de calcul à pleine puissance, et des « illegal memory access » au chargement d'un LLM ; aux valeurs d'origine,
aucun écart. Les contrôles d'Aria-Bench (voir plus bas) s'ajoutent donc au rendu :

- **Auto-contrôle** (20 s, au départ) : des erreurs de calcul et de mémoire sont injectées exprès, le test doit toutes
  les retrouver. Sinon, ses verdicts ne valent rien sur ce PC : l'assistant se fie au seul rendu 3D, et le dit.
- **Calcul vérifié** (1 min) en tête de chaque palier qui touche au cœur : paliers d'Équilibre et d'Économie, réglage de
  base et paliers de Performance. C'est le juge le plus sévère : un palier instable est rejeté en une minute, et le banc 3D
  (2 min, 3 pour le réglage de base) tourne ensuite sur une carte déjà chaude. La mesure de départ aux valeurs d'usine n'en
  a pas : c'est la référence.
- **Mémoire vidéo** (2 min, sans banc 3D) pour chaque palier mémoire : 40 s de calcul seul, puis 80 s de mémoire seule.
  Une référence d'une minute au réglage retenu précède le premier palier, pour que +250 soit déjà comparé. Le palier
  échoue au premier mot relu faux, ou s'il ne va pas plus vite que le précédent (au moins 0,5 % de bande passante en
  plus) : au-delà d'un certain point, la GDDR6X corrige ses erreurs en renvoyant les données, et ralentit au lieu de planter.
- **Cœurs Tensor** (1 min, cartes RTX seulement, à la validation) : calcul INT8 sur les cœurs Tensor, par l'API CUDA du
  pilote (rien à installer de plus), chaque résultat comparé au calcul exact fait sur le processeur. Un seul résultat faux
  et le réglage est jugé instable : une IA locale donnerait des résultats faux ou planterait. Si le test n'est pas
  possible (pilote sans CUDA, carte sans cœurs Tensor), il est noté « non testé » dans le rapport et ne juge pas le palier.
- **Transitions** (2 min, toutes les cartes, à la validation) : un test soutenu à pleine charge ne traverse jamais les
  états bas de la carte, où la fréquence mémoire et la tension du cœur sont ailleurs. Le contrôle fait donc des cycles :
  la mémoire est écrite, la carte se repose 3 s (le pilote redescend), la mémoire est relue, puis des rafales de calcul
  vérifié à 5, 20, 50 et 100 % de charge font traverser les états, la mémoire étant relue après chaque phase. Un mot de
  mémoire faux ou un résultat de calcul différent, et le réglage est jugé instable. Le contrôle relève aussi l'état de la
  carte (par `nvml.dll`) pour prouver qu'elle a bougé : si elle a presque gardé le même état (un autre programme la
  charge, mode « performances maximales »), ou si l'état n'a pas pu être relevé, le verdict est « à surveiller », jamais
  « réussi » sur la foi d'un test qui n'a rien fait traverser. Ne touchez à rien pendant ces 2 minutes : le repos compte.
- **Validation** : aux 15 minutes de banc s'ajoutent 2 min de transitions, 1 min de cœurs Tensor (cartes RTX), 2 min de
  calcul vérifié, et 2 min de mémoire si elle est poussée.
- Les tuiles de résultat montrent ce qui a été vérifié : « Calcul vérifié » (exécutions, écarts) et « Mémoire vidéo »
  (bande passante, passes, erreurs).

Échap ou « Arrêter la mesure » pendant un contrôle : le palier n'est pas jugé, l'assistant propose de le refaire.
Si le banc d'essai bute sur une limite d'images (V-Sync, limite du pilote), l'assistant refait la mesure à la définition
supérieure pour charger la carte à fond. Sur un portable, branche-le sur secteur : sur batterie, la carte est bridée.

| Mode | Ce qu'il cherche | Comment |
|---|---|---|
| **Équilibre** (en premier) | Les mêmes FPS avec moins de watts | Mesure de départ aux valeurs d'usine, plafond à la fréquence haute que la carte atteint régulièrement en jeu (90e centile), puis décalage GPU croissant : + 100, + 30, puis + 15 MHz |
| **Économie** | Encore moins de watts et de bruit | Part du réglage d'Équilibre et baisse le plafond : environ 5 %, puis 2,5 %, puis 15 MHz, 15 % au plus. À chaque palier, la perte mesurée s'affiche (« Fréquence -5 %, -48 W, -6 °C ») et tu décides. Ensuite, en option : la limite de puissance baisse à son tour (voir « Les watts dans chaque mode ») |
| **Performance** | La fréquence la plus haute qui reste stable | Part de la courbe d'usine (décalage GPU nul), sans plafond, limite de puissance au maximum de la carte ; mesure ce réglage de base, puis décalage croissant : + 60, + 30, puis + 15 MHz. Le décalage d'Équilibre ne sert pas de départ : le plafond ne l'a éprouvé qu'en bas de la courbe |

- **Les watts dans chaque mode** : la limite de puissance n'est qu'un plafond de consommation, elle ne rend pas la carte
  instable. Performance la met donc au maximum dès le départ (à 320 W, Équilibre reste souvent bridé par ses watts), cherche
  le décalage par paliers, et juge ensuite les watts en plus dans son avis. Économie baisse le plafond de fréquence : moins
  de fréquence, c'est moins de tension, donc moins de watts et de chaleur, que la perte affichée à chaque palier compte
  (FPS, W, °C). Le plafond garde une fréquence régulière ; une limite de watts garantit en plus une consommation maximale,
  donc un maximum de chaleur et de bruit, même dans les scènes les plus lourdes, où la fréquence varie alors davantage.
  C'est pourquoi, après le plafond, Économie propose **« Baisser les watts »** (facultatif) : la limite de puissance
  descend par paliers, en partant de la consommation mesurée au plafond retenu (au-dessus, elle ne changerait rien), puis
  d'environ 10 %, 5 % et 5 W, sans passer sous 60 % de la valeur d'usine. Chaque palier se mesure comme les autres, et tu
  juges la perte. Sur les cartes sans plafond (Maxwell, Pascal), c'est directement la limite de puissance qui baisse.
- **Avis d'Aria à la fin de Performance** : le gain est comparé au réglage d'Équilibre (FPS, watts, température,
  FPS par watt). Moins de 3 % de FPS en plus, ou plus de 3 W par FPS gagné : « ne vaut pas le coup », et « Revenir à
  Équilibre » passe en tête ; au moins 8 % pour 3 W par FPS au plus : « vaut le coup » ; entre les deux : « gain réel mais
  cher ». Les mesures d'Équilibre viennent de sa validation de 15 minutes si elle a réussi.
- **Équilibre débloque les deux autres.** Son résultat (réglage retenu, mesure de départ, jeu, carte, pilote) est gardé
  dans `equilibre.json` : Économie part de lui, Performance en garde le décalage mémoire, et tous deux se comparent à la même mesure. Il est invalidé si tu
  changes de carte graphique ; après une mise à jour du pilote, refaire Équilibre est conseillé.
- **Recherche du grossier vers le fin** : grands pas tant que ça tient, puis pas moyens à partir du dernier palier
  stable, puis un dernier affinage (exemple : +100 ✓, +200 ✓, +300 ✗, +230 ✓, +260 ✗, +245 ✓).
- **Marge de sécurité** : le résultat garde toujours un cran sous le dernier palier stable, même quand tout a tenu
  jusqu'à la borne : 15 MHz pour le décalage GPU (Équilibre, Performance), 250 MHz pour la mémoire. Dans l'exemple,
  +230 est gardé plutôt que +245.
- **Verdict à chaque palier** : automatique pour Équilibre et Performance (images, calculs, mémoire, plantage) ; pour
  Économie, la perte jugée acceptable ou non, c'est toi (un calcul faux ou un plantage y reste automatique). Un plantage
  du pilote détecté par Windows fait passer à un palier plus prudent.
- **Équilibre fait toujours le parcours complet** : paliers du cœur, puis paliers mémoire, puis validation de 15 minutes,
  sans question entre les étapes (environ 45 minutes sur une RTX 4080 SUPER). C'est lui qui sert de base aux deux autres modes.
- **Mémoire** : paliers de + 250 MHz jusqu'à + 1 000, chacun avec son test de la mémoire vidéo. Toujours testée par
  Équilibre, en option à la fin de Performance.
- **Validation de 15 minutes** sur le réglage retenu, avant de le garder (enchaînée par Équilibre, conseillée pour les
  autres) : un réglage peut tenir 3 minutes et lâcher au bout d'un quart d'heure. En cas de problème, il recule encore d'un cran (la mémoire, si c'est elle qui a
  relu faux).
- **À la fin, c'est toi qui choisis** : garder au démarrage, garder jusqu'au redémarrage, ou tout annuler.
- **Rapport de chaque passage** : à la fin de chaque mode, terminé ou abandonné, Aria écrit `reglage-gpu_<date>.txt`
  dans le dossier Rapports (type « Réglage GPU » dans la page Rapports, bouton « Voir le rapport » en fin d'assistant).
  On y trouve la conclusion d'Aria (gain en FPS et en watts, où et pourquoi chaque recherche s'est arrêtée, validation,
  comparaison avec l'Équilibre précédent, conseil), le tableau départ / résultat, le déroulé palier par palier avec la
  raison de chaque verdict (calculs faux, mémoire pas plus rapide, plantage, mesure faussée…), les contrôles du résultat
  et les incidents du pilote notés par Windows pendant le passage.

Limites connues : le décalage s'applique à toute la courbe, y compris aux basses tensions du bureau, alors que les
mesures se font surtout à pleine charge ; le contrôle des transitions de la validation fait traverser les états bas
pendant quelques cycles, pas toutes les situations du bureau, et le garde-fou signale un éventuel plantage au repos après
coup. Il suit la première carte NVIDIA de même nom : avec deux cartes identiques, il peut relever l'autre. Le rendu du banc ne
sollicite ni les cœurs de ray tracing ni les cœurs Tensor (DLSS) : un jeu qui s'en sert peut révéler un réglage que le
banc n'a pas vu. Le contrôle des cœurs Tensor de la validation ne couvre que le mode INT8 : les modes FP16, BF16 et FP8
qu'utilisent aussi les IA locales ne sont pas testés. Les contrôles de calcul, de mémoire et de cœurs Tensor réduisent le
risque sous une IA locale ou un rendu, sans le supprimer : essaie ton usage réel avant de garder un réglage au démarrage.

## Banc d'essai Aria

`Aria-Bench.exe`, livré à côté d'Aria Cockpit, dessine une scène 3D générée par le programme (rien à télécharger) :
terrain et montagnes, ville de tours aux fenêtres éclairées, soleil de fin de journée avec ombres portées, lumières
néon, occlusion ambiante, halo lumineux. Il tourne dans son propre processus : si un réglage fait planter le pilote,
Aria Cockpit reste debout et le constate. Rendu interne en 1080p, 1440p ou 4K (16:9, bandes noires si l'écran est en
16:10), affichage sans V-Sync.

| Préréglage | Terrain | Objets | Ombres | Lumières néon | Occlusion ambiante | Halo |
|---|---|---|---|---|---|---|
| Faible | 256² | 4 096 | 1024 px, nettes | 8 | non | non |
| Moyen | 512² | 12 100 | 2048 px, adoucies | 32 | 8 échantillons | 3 niveaux |
| Élevé | 768² | 28 900 | 4096 px, adoucies | 64 | 12 échantillons | 4 niveaux |
| Ultra | 1024² | 57 600 | 4096 px, très adoucies | 96 | 16 échantillons | 5 niveaux |

- **Vérification des images** : une image de contrôle (toujours le même instant de la scène) est calculée après la
  chauffe, puis recalculée toutes les 3 secondes et comparée au pixel près. Sur une carte stable, le résultat est
  identique. En cas d'écart, l'image est recalculée aussitôt : si elle redonne exactement le même résultat, c'est le
  pilote qui a réoptimisé ses shaders (écarts d'un ou deux niveaux, stables) et la référence est mise à jour ; sinon,
  c'est une erreur de calcul, typique d'un undervolt ou d'un overclocking trop poussé. `--images` enregistre alors la
  référence, l'image fautive et la carte des écarts en BMP.
- **Mesures** : FPS moyens et médians, 1 % les plus bas, temps par image, saccades (images plus de 2,5 fois plus longues
  que la normale). Les premières secondes de chaque passe ne comptent pas (montée en fréquence).
- **Contexte** : alimentation (secteur ou batterie), fréquence de l'écran ; une mesure collée à une limite (V-Sync,
  limite d'images du pilote, 60 ou 30 FPS) est signalée « plafonnée » : la carte n'y est pas mesurée à fond. Le temps
  passé hors du premier plan (`arrierePlanS`) est noté aussi : le pilote bride alors la fenêtre.
- **Journal** : `bench-<date>.json` (et `bench-dernier.json`) à côté de l'exe : carte, pilote, contexte, résultats,
  erreurs. C'est lui qu'Aria Cockpit lit.
- **Contrôles de stabilité** (`--calcul`, `--vram`, `--tenseurs`, `--transitions`, les deux premiers repris du « Test VRAM discriminant » de la session Aria Pilote),
  dans une petite fenêtre au lieu du rendu 3D. Le calcul vérifié fait faire à un million de fils la même longue chaîne
  de multiplications-additions, et compare chaque résultat à celui de la première exécution. Le test mémoire écrit 70 %
  de la mémoire vidéo libre, sans dépasser ce qui reste vraiment libre sur la carte moins 1 Go (les autres programmes
  comptent : un test qui déborde passe en mémoire système et ne mesure plus que le PCIe). Chaque mot reçoit une valeur
  calculée d'après l'adresse et la passe ; le test relit tout et compte les écarts sur la carte
  elle-même, une passe sur deux dans un ordre mélangé, comme l'inférence d'un LLM. Avec `--vram`, le calcul tourne seul
  le premier tiers du temps, puis la mémoire seule, pour une bande passante propre. Avec `--tenseurs`, chaque warp de la
  carte multiplie en boucle des tuiles 16 × 16 d'entiers INT8 prises dans un réservoir de 64 paires, sur les cœurs Tensor
  (instructions `wmma` d'un noyau PTX embarqué en texte, que le pilote compile lui-même : `nvcuda.dll` suffit, sans le kit
  CUDA). L'INT8 vers INT32 est exact, sans arrondi : le résultat attendu se calcule sur le processeur, et chaque résultat
  relu qui en diffère est compté. Le test vise la même carte que le banc (par son identifiant local) et demande une carte
  Turing ou plus récente (RTX 20, capacité de calcul 7.5). Avec `--transitions`, 0,5 à 2 Gio de mémoire sont écrits, puis la
  carte alterne repos de 3 s et quatre phases de 3 s (rafales de calcul vérifié à 5, 20, 50 et 100 % de charge, même shader
  et même référence que `--calcul`), la mémoire étant relue après le repos et après chaque phase ; l'état de performance
  et les fréquences du cœur et de la mémoire sont relevés toutes les 100 ms (NVML, lecture seule). Le journal gagne une section
  `stabilite` : statut (`reussi`, `attention`, `echec`), raisons, exécutions et écarts, passes, mots faux, bande passante,
  et pour les cœurs Tensor exécutions, résultats faux, débit médian (en TOPS, une information, pas un verdict) ou raison
  du « non testé » ; pour les transitions cycles, mots faux, écarts de calcul, états observés, plages de fréquence et
  nombre de changements, phase par phase.

Lancement à la main (Échap arrête) :

    Aria-Bench.exe                                  Élevé, 1080p puis 1440p puis 4K, 20 s chacune
    Aria-Bench.exe --qualite tout --def 1440        Les quatre préréglages en 1440p
    Aria-Bench.exe --qualite ultra --def 4k --duree 60 --fenetre --debug --images --sortie resultat.json
    Aria-Bench.exe --calcul --duree 60              Calcul vérifié à pleine puissance
    Aria-Bench.exe --vram --duree 90                Calcul seul (un tiers du temps), puis mémoire vidéo seule
    Aria-Bench.exe --vram --precedent palier.json   Idem, et la bande passante doit dépasser celle de palier.json
    Aria-Bench.exe --tenseurs --duree 60            Cœurs Tensor : calcul INT8 vérifié bit à bit (RTX 20 et plus)
    Aria-Bench.exe --auto-controle                  Erreurs injectées exprès : le test doit toutes les retrouver
    Aria-Bench.exe --tenseurs --auto-controle       Idem pour les cœurs Tensor
    Aria-Bench.exe --transitions --duree 120        Repos et rafales de plus en plus chargées : mémoire et calcul vérifiés
    Aria-Bench.exe --transitions --auto-controle    Idem pour les transitions

`--debug` active la couche de diagnostic de Direct3D (fonctionnalité facultative « Outils graphiques » de Windows) :
les performances mesurées ne sont alors pas représentatives.

## Mises à jour

- **Windows Update** : interface officielle de Windows. Cochées d'office : sécurité, correctifs, antivirus.
  Jamais cochés d'office : pilotes proposés par Windows Update, nouvelles versions de Windows, préversions.
  Sous chaque mise à jour : la description de Microsoft, le nombre de failles de sécurité corrigées (CVE) et un lien
  vers l'article KB ou la page d'information de Microsoft.
- **Historique de Windows Update** : les 40 dernières opérations, y compris ce que Windows fait seul en arrière-plan
  (Microsoft Store, plateforme de sécurité…), avec leur résultat, la mention « depuis Aria Cockpit » pour celles lancées
  depuis Aria et un lien « En savoir plus ». Les définitions Defender, installées plusieurs fois par jour, sont
  regroupées : seule la plus récente est affichée. Relu à chaque ouverture de la page et après chaque installation.
- **Applications** : winget (gestionnaire officiel de Windows). Une ligne mal lue n'est jamais proposée.
  Après la recherche, Aria lit en arrière-plan les notes de version de chaque application (`winget show`) : un lien
  « Notes de version de l'éditeur », et un aperçu du texte quand le paquet le contient. Tous les paquets n'en
  fournissent pas. Les libellés de winget sont reconnus en français et en anglais. Seules les adresses web (http, https)
  sont ouvertes, dans le navigateur, sans les droits administrateur.
- **Pilote NVIDIA** : comparaison avec le dernier pilote Game Ready, via le service de recherche du site
  NVIDIA (non officiel). Téléchargement par le navigateur, l'installation reste celle de NVIDIA.
- **BIOS** : version installée et lien de recherche vers la page support ; jamais mis à jour par Aria Cockpit.
- **Aria Cockpit lui-même** : au lancement, un bandeau signale une nouvelle version publiée sur ce dépôt. « Voir »
  montre ce qui change et propose de la télécharger. Rien n'est téléchargé sans ton clic. Le fichier vient de la release
  de ce dépôt, en HTTPS ; il est écrit dans `cache\`, dans le dossier des données, et n'est gardé que si sa taille et son
  empreinte SHA-256 sont celles que GitHub annonce. Sinon il est supprimé.
  Un second clic, « Installer et relancer », met la version en cours de côté dans `Sauvegardes\versions`, remplace
  `Aria-Cockpit.exe` et `Aria-Bench.exe` à l'endroit où tu les as dézippés, puis relance Aria. Si une étape échoue, tout
  est remis comme avant. Une seule version est gardée, la précédente : « Revenir à la version gardée », dans Paramètres,
  la remet en place et garde à son tour celle que tu quittes. La recherche au lancement se décoche dans Paramètres.

Un point de restauration Windows est créé avant chaque installation (Aria Cockpit ne désinstalle pas les mises à jour).
Les applications à mettre à jour qui sont ouvertes sont listées avec un compte à rebours de 20 s, puis fermées
normalement (fermeture forcée au bout de 10 s) ; on peut aussi les fermer tout de suite, les exclure ou annuler.
Le téléchargement des applications s'affiche en direct (« Téléchargement · 45 % · 44 Mo / 98 Mo »). Le rapport
`mises-a-jour_<date>.txt` garde, pour chaque mise à jour, les failles corrigées et le lien vers l'article ou les notes
de version.

## Nettoyage

| Élément | Coché | Méthode |
|---|---|---|
| Fichiers temporaires (utilisateur et Windows) | oui | fichiers ni créés ni modifiés depuis 7 jours ; fichiers en cours d'utilisation ignorés |
| Cache d'Optimisation de la distribution | oui | `Delete-DeliveryOptimizationCache` (commande officielle) |
| Anciens composants des mises à jour | oui | `DISM /Online /Cleanup-Image /StartComponentCleanup`, sans `/ResetBase` |
| Caches de shaders anciens (plus de 30 jours) | non | fichiers de cache ni créés ni modifiés depuis 30 jours ; les caches récents sont gardés |
| Caches de shaders (NVIDIA, DirectX, AMD, Intel) | non | tous les caches ; à vider en cas de saccades après une mise à jour du pilote |
| Rapports de plantage (minidumps, blocages du pilote graphique) | non | utiles pour diagnostiquer un écran bleu ou un blocage du pilote |
| Miniatures de l'Explorateur | non | Nettoyage de disque (`cleanmgr /sagerun`) ; elles se reconstruisent à l'ouverture des dossiers |
| Ancienne installation de Windows (`Windows.old`) | non | Nettoyage de disque (`cleanmgr /sagerun`) ; plus de retour à la version précédente |

Garde-fous : seuls ces emplacements sont touchés ; aucun lien (jonction, lien symbolique) n'est suivi ; une racine
dangereuse (racine du disque, dossier Windows, profil, Program Files…) est refusée ; le dossier `TEMP` n'est accepté que
s'il s'appelle bien « Temp ». La corbeille et les documents ne sont jamais touchés. Une suppression est définitive.

L'âge d'un fichier est la plus récente de sa date de création et de sa date de modification : un fichier sorti aujourd'hui
d'une archive garde la date de modification d'origine, parfois vieille de plusieurs années, et serait supprimé à tort sur
cette seule date. Pour les caches de shaders, Windows ne dit pas quand un cache a servi pour la dernière fois : un jeu
lancé souvent mais dont le cache n'a pas changé depuis un mois recompilera ses shaders, avec quelques saccades à ses
premières parties. Le cache de shaders NVIDIA grossit sans limite quand sa taille est réglée sur « Illimité » (ce qu'Aria
propose dans Optimisation) : c'est le prix de l'absence de recompilation. Les caches cochés ensemble ne sont comptés
qu'une fois dans le total. Le fichier de la veille prolongée (`hiberfil.sys`) ne se supprime pas ici : il se libère par
le réglage « Veille prolongée et démarrage rapide » d'Optimisation, qui se restaure.

Les miniatures sont vidées par Nettoyage de disque, et non fichier par fichier : l'Explorateur garde ces fichiers
ouverts. Deux éléments ne sont pas proposés : les journaux de l'installateur de composants (`Logs\CBS`), que Windows
renouvelle lui-même (aucun fichier de plus de 30 jours sur le PC d'essai), et le cache de téléchargement de Windows
Update, pour lequel Aria n'a pas trouvé de commande officielle.

## Fiche PC (HTML)

Boutons « Exporter en HTML » (Mon PC) et « Exporter la fiche PC » (Rapports) : un seul fichier autonome (matériel,
diagnostic, réglages, dernières actions), thème néon à l'écran et version claire à l'impression ou en PDF. La case
« Masquer les infos personnelles », cochée par défaut, remplace le nom du PC et de l'utilisateur, y compris dans les
chemins.

## Sauvegardes et rapports

Tout est rangé dans un seul dossier, dans ton profil : `C:\Users\<toi>\.Aria-Cockpit` (`%USERPROFILE%\.Aria-Cockpit`).

- Sauvegardes des valeurs d'origine : `Sauvegardes`
- Rapports : `Rapports`
- Réglage GPU en place et journal de la tâche de démarrage : `gpu-profile.json` et `gpu-profile.log`
- Profils GPU enregistrés : `profils.json` ; résultat d'Équilibre : `equilibre.json` ; courbe de ventilation : `ventilateur.json`, courbes enregistrées : `ventilateur-profils.json`
- Limite de charge à réappliquer (ASUS, Lenovo) et journal de sa tâche : `limite-charge.json` et `limite-charge.log`
- Journal des erreurs : `erreurs.log`

Tu peux tout ouvrir et lire, mais seuls les administrateurs peuvent y écrire : Aria Cockpit tourne en administrateur et
fait confiance à ces fichiers (la Restauration réécrit le registre d'après les sauvegardes, la tâche de démarrage applique
le réglage GPU), alors un programme lancé sans droits ne doit pas pouvoir les modifier.

Pour la même raison, les tâches de démarrage (profil GPU, limite de charge) ne lancent pas l'exe que tu as dézippé :
elles tournent en administrateur sans fenêtre UAC, et un programme sans droits pourrait remplacer cet exe. Elles lancent
une copie rangée dans `C:\Program Files\Aria Cockpit`, où seuls les administrateurs écrivent. Aria la remet à jour à
chaque lancement, y repointe les tâches créées par une version plus ancienne, et la supprime quand plus aucune tâche
ne s'en sert.

**Ménage automatique**, une fois par jour au plus, au lancement :

| Élément | Règle |
|---|---|
| Rapports, fiches PC et rapports de réglage GPU | supprimés au-delà de 6 mois (réglable) |
| Sauvegardes | supprimées au-delà de 12 mois, sauf les 10 plus récentes, toujours gardées quel que soit leur âge (réglables) |
| `erreurs.log`, `gpu-profile.log` et `limite-charge.log` | au-delà de 1 Mo, archivés dans `nom-precedent.log` (qui remplace l'archive précédente) |

Seuls les fichiers créés par Aria Cockpit sont concernés, reconnus à leur nom ; leur âge se lit dans ce nom
(`rapport_2026-10-26_211350.txt`). Un fichier ajouté à la main n'est jamais supprimé, et les réglages en place (réglage
GPU, Équilibre, profils, courbes de ventilation) ne sont jamais touchés. Le résultat du ménage est noté dans `erreurs.log`.

### Paramètres

« Paramètres », en bas du menu latéral, ouvre les paramètres de l'application elle-même (enregistrés dans
`reglages.json`, dans le dossier des données ; jusqu'à la 0.26 il s'appelait `parametres.json`, qui est repris une fois puis laissé tel quel). Tant que tu n'y touches pas, Aria se comporte comme avant.

- **Démarrage** : « Démarrer Aria Cockpit avec Windows » (la même option que dans le menu de l'icône), avec la courbe
  de ventilation qui sera relancée et l'état de la tâche du profil GPU.
- **Fenêtre et icône** : ce que fait la croix. « Ranger seulement si quelque chose est actif » (réglage d'origine),
  « toujours ranger » ou « toujours arrêter ». Avec « toujours arrêter », une courbe de ventilation en cours rend la
  main au pilote à la fermeture, et une opération en cours demande confirmation. La notification affichée quand la
  fenêtre se range peut être coupée.
- **Installation** : où tourne cette Aria (dossier d'installation, copie de démarrage ou exe lancé ailleurs), la version
  installée dans `programme\`, un bouton pour ouvrir ce dossier, la case « Proposer l'installation quand l'exe est lancé
  hors de son dossier » (c'est ici qu'on la remet après « Ne plus me proposer »), et le raccourci du Bureau : créé ou
  mis à jour s'il pointe ailleurs, retiré (après confirmation) seulement s'il pointe vers l'exe installé.
- **Données** : chemin du dossier, sa taille, le nombre de rapports et de sauvegardes, et un bouton pour l'ouvrir. Son
  emplacement ne se change pas : seuls les administrateurs peuvent y écrire, ce qui empêche un programme sans droits d'y
  glisser un réglage que les tâches de démarrage appliqueraient.
- **Durées de conservation** : nombre de mois pour les rapports et pour les sauvegardes, et nombre de sauvegardes
  toujours gardées. « Enregistrer » ne supprime rien : si les nouvelles durées font disparaître des fichiers, Aria dit
  combien avant d'enregistrer, et le ménage quotidien s'en charge ensuite. « Faire le ménage maintenant » les applique
  tout de suite, après confirmation.

Jusqu'à la 0.21, les données étaient dans `C:\ProgramData\AriaCockpit` (avant encore `C:\ProgramData\Aria`, 0.13 et
0.14, ou `C:\ProgramData\PCTune`, 0.12 et avant) : ce dossier est déplacé automatiquement au premier lancement, les
sauvegardes restent donc restaurables. S'il ne peut pas l'être (fichier ouvert, profil sur un autre disque), Aria
continue d'utiliser l'ancien.

Une restauration suit le même parcours qu'une application (nouvelle sauvegarde, point de restauration, vérification,
rapport) : elle peut donc elle-même être annulée.

## Limites à connaître

- **Toute l'appli demande les droits administrateur**, même pour lire. Elle en a besoin pour le registre, les services,
  le pilote NVIDIA et les tâches planifiées.
- **L'exe n'est pas signé.** Windows SmartScreen peut afficher un avertissement au premier lancement.
- **L'installation par l'exe ne contrôle pas le fichier qu'elle copie.** Elle recopie l'exe que tu viens de lancer,
  tel quel : aucune empreinte n'est vérifiée (c'est la mise à jour intégrée qui contrôle le SHA-256). Les fichiers
  installés n'ont plus la marque « téléchargé depuis Internet », puisque tu as lancé l'exe et accepté l'installation :
  Windows ne redemandera donc pas son avertissement à chaque ouverture depuis le raccourci.
- **Les mises à jour d'Aria Cockpit ne s'installent jamais seules.** Il faut un clic pour télécharger, un second pour
  installer. Lancée par le démarrage automatique, Aria tourne depuis sa copie de `Program Files` et ne se remplace pas :
  ouvre-la depuis ton exe pour la mettre à jour.
- **Revenir à une version d'avant la 0.27 laisse un fichier derrière.** Ces versions ne savent pas effacer
  `Aria-Cockpit.exe.ancien`, laissé à côté de l'exe par le remplacement : il part à la mise à jour suivante, ou à la main.
- **La relance d'une mise à jour arrête la courbe de ventilation.** Le pilote NVIDIA reprend la main ; la courbe ne
  repart seule que si « Démarrer avec Windows » est activé.
- **L'empreinte ne dit pas qui a publié le fichier.** Elle vient de GitHub, comme le fichier : elle prouve qu'il est
  arrivé intact, pas que la release est bien celle de l'auteur. Cette garantie-là repose sur le compte GitHub de
  l'auteur. À partir de la version qui suit la 0.26.0, le workflow de release joint à chaque zip une attestation de
  provenance, vérifiable avec `gh attestation verify` : l'appli, elle, ne la contrôle pas. Les releases de ce dépôt sont
  immuables depuis le 13 novembre 2026 : une fois publiée, une release ne change plus de fichiers et son tag ne bouge
  plus. Celles publiées avant, jusqu'à la 0.26.0 comprise, ne le sont pas.
- **Le nettoyage supprime pour de bon.** Les fichiers temporaires et les caches effacés ne passent pas par la corbeille,
  et la page Restauration ne les ramène pas : elle restaure les réglages, pas les fichiers.
- **L'appli écrit en dehors de son dossier de données** : une copie de l'exe dans `C:\Program Files\Aria Cockpit` pour le
  démarrage avec Windows, des tâches planifiées, et ses propres exes quand tu installes une mise à jour. Ses fichiers de
  travail restent dans son dossier, sous `cache\`.
- **La table des cartes NVIDIA vient d'un dépôt tiers**, lu en ligne. Si la lecture échoue, l'appli utilise la copie
  qu'elle embarque, qui peut être plus ancienne.
- **Le BIOS n'est jamais mis à jour.** Aria Cockpit le lit et explique les réglages à y faire ; le seul qu'il peut y
  écrire est la limite de charge de la batterie des portables Dell et HP, quand tu l'appliques et le confirmes.

Projet personnel, sans audit de sécurité indépendant. La liste complète de ce que l'appli écrit et des adresses qu'elle
contacte est dans [docs/FICHE.md](docs/FICHE.md).
## Version console

    Aria.Cli                        Diagnostic, état actuel, liste à cocher, application des choix validés
    Aria.Cli --simulation           Affiche tout ce qui serait proposé, sans rien modifier
    Aria.Cli --restaurer [fichier]  Revient aux valeurs d'une sauvegarde (même liste à cocher)
    Aria.Cli --aide                 Aide

## Compiler soi-même

Prérequis :

- Windows 11
- [SDK .NET 10](https://dotnet.microsoft.com/download)
- Pour un éditeur : Visual Studio 2026 (version 18) ou plus récent, ou VS Code avec l'extension C# Dev Kit.
  Visual Studio 2022 ne sait pas cibler .NET 10.

Le plus simple : double-cliquer sur **`Lancer Aria Cockpit.cmd`**. Le script demande les droits administrateur, installe
le SDK .NET 10 via winget s'il manque, compile `publish\Aria-Cockpit.exe` et le banc d'essai `publish\Aria-Bench.exe`, puis
ouvre l'interface.

À la main, dans un terminal **administrateur** :

    dotnet run --project src/Aria.Gui                # lancer
    dotnet publish src/Aria.Gui -c Release           # exécutable unique autonome
    dotnet publish src/Aria.Gui -c Release -p:SelfContained=false   # version légère (runtime .NET 10 requis)
    dotnet publish src/Aria.Bench -c Release -r win-x64 -p:SelfContained=true -o <dossier d'Aria-Cockpit.exe>   # banc d'essai
    dotnet test tests/Aria.Tests -c Release          # tests (sans droits administrateur ni carte NVIDIA)

Résultat : `src/Aria.Gui/bin/Release/net10.0-windows/win-x64/publish/Aria-Cockpit.exe`

Version console en simulation, depuis la racine du projet :

    powershell -ExecutionPolicy Bypass -File outils\Lancer-Aria-Cockpit.ps1 -Console -Simulation

## Structure du projet

- `src/Aria.Core` : moteur (détection, diagnostic, réglages, NVIDIA, télémétrie et réglage GPU, confidentialité,
  mises à jour, nettoyage, sauvegarde, rapports), sans interface
- `src/Aria.Gui` : interface Windows 11 (WPF + WPF-UI) → `Aria-Cockpit.exe` ; l'icône de la zone de notification est
  dans `Services/TrayIcon.cs` (Windows Forms n'y sert qu'à elle), sa logique dans `Aria.Core/Tray`
- `src/Aria.Cli` : version console → `Aria.Cli.exe`
- `src/Aria.Bench` : banc d'essai 3D (Direct3D 12) → `Aria-Bench.exe` ; contrôles de stabilité dans `Stability/`.
  Shaders dans `Shaders/*.hlsl`, précompilés dans `Shaders/Compiled` par `outils/compiler-shaders.py` (rendu) et
  `outils/compiler-shaders-calcul.py` (contrôles, avec le compilateur fourni avec Windows) : aucun compilateur n'est
  livré avec l'exe
- `tests/Aria.Tests` : tests xUnit de la logique d'Aria.Core et des verdicts d'Aria-Bench (analyse de performance,
  recherche des paliers, origine d'usine, profil GPU, lecture de NVIDIA App sur bases factices, journal du banc,
  contrôles de stabilité, incidents du pilote, avis de Performance, courbe de ventilation, état de l'icône et règle de
  fermeture, tâche « Démarrer avec Windows », reprise de la courbe, relais entre versions) ; rien n'y touche à la carte
  ni au système
- `config/bios/*.json` : base de connaissances BIOS par marque (où trouver chaque option)
- `config/gpus/geforce.json` : table des cartes GeForce (architecture, mémoire, bureau ou portable, RTX)
- `src/Aria.Gui/Assets/logo.svg` : source du logo (à rendre avec Chromium) ; `Aria-Cockpit.ico` en est le rendu de 16 à 256 px

Les fichiers BIOS sont intégrés à l'exécutable. Pour corriger un chemin sans recompiler : créer un dossier `bios` à
côté d'`Aria-Cockpit.exe` et y placer le fichier modifié (même nom) ; il remplace alors la version intégrée.

## Crédits

- Développé par Jérémy Zemani. Anciennement Aria (versions 0.13 et 0.14) et PC-Tune (jusqu'à la 0.12).
- Code d'Aria Cockpit sous licence MIT (`LICENSE`). Les bibliothèques intégrées aux exe (paquets NuGet ci-dessous et,
  pour la version autonome, le runtime .NET) sont listées avec leurs copyrights et le texte de leurs licences dans
  `THIRD-PARTY-NOTICES.txt`, joint aux deux zips de chaque release.
- Interface : [WPF-UI](https://github.com/lepoco/wpfui) (MIT) et CommunityToolkit.Mvvm (MIT). Polices
  [Space Grotesk](https://github.com/floriankarsten/space-grotesk) et [IBM Plex Mono](https://github.com/IBM/plex),
  communes aux applis Aria, sous licence SIL Open Font License 1.1 (fichiers et textes dans `src/Aria.Gui/Assets/Fonts`).
- Banc d'essai : Direct3D 12 et DXGI pour .NET par [Vortice.Windows](https://github.com/amerkoleci/Vortice.Windows) (MIT) ;
  shaders compilés avec le [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler) de Microsoft.
- Identifiants des fonctions et réglages NVIDIA : [SDK NVAPI](https://github.com/NVIDIA/nvapi) (MIT).
- Télémétrie et réglage GPU : [NVML](https://docs.nvidia.com/deploy/nvml-api/) ; structures relues dans la bibliothèque
  officielle [nvidia-ml-py](https://pypi.org/project/nvidia-ml-py/).
- Table des modèles de cartes NVIDIA : [ZenitH-AT/nvidia-data](https://github.com/ZenitH-AT/nvidia-data)
  (domaine public). Copie intégrée dans `src/Aria.Core/Updates/nvidia-gpu-data.json`, mise à jour en ligne si possible.
- Recommandations G-SYNC : [Blur Busters, G-SYNC 101](https://www.blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/14/).
- Réglages de confidentialité : documentation Microsoft (Policy CSP et « Manage connections from Windows operating
  system components to Microsoft services »).
- Limite de charge : interfaces WMI du BIOS publiées par Dell (Endpoint-Management-Script-Library) et HP (HP Client
  Management) ; protocoles ASUS et Lenovo relevés dans [G-Helper](https://github.com/seerge/g-helper), le pilote
  Linux asus-wmi et [Lenovo Legion Toolkit](https://github.com/BartoszCichecki/LenovoLegionToolkit) (aucun code
  repris, seulement les identifiants de l'interface). Repris de CTI-Cockpit pour Dell.
