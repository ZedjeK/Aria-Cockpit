# Journal des modifications

Les versions jusqu'à la 0.26.0 sont décrites dans les
[notes de chaque release](../../releases).

## Non publié

## 0.34.0

### Ajouté

- Espace disque : coche des fichiers et des dossiers dans le tableau, les plus gros fichiers ou une recherche, puis
  mets-les à la corbeille de Windows. Un aperçu montre d'abord ce qui part et ce qui reste, avec la raison ; rien ne bouge
  avant ton accord. Les vues suivent sans nouvelle analyse.
- Espace disque : un onglet « Doublons » trouve les fichiers identiques, octet pour octet, dans toute l'analyse ou dans un
  dossier. Coche les copies en trop d'un geste, en gardant la plus ancienne, la plus récente ou celles d'un dossier. Une
  copie au moins reste toujours : elle est relue en entier avant que les autres partent à la corbeille.
- Espace disque : ce que la corbeille ne garderait pas (trop gros, clé USB, dossier réseau, fichier en ligne) reste à sa
  place au lieu d'être effacé. Windows, les programmes, les autres comptes, les données d'Aria et tes dossiers personnels
  eux-mêmes sont protégés.

### Modifié

- Mises à jour : l'appli cherche une nouvelle version au lancement, puis une fois par jour si elle reste dans son icône.
  La même case des Paramètres coupe tout, et rien ne s'installe sans ton accord.

### Corrigé

- Clavier : après la fermeture d'un dialogue, le Narrateur annonce de nouveau le bouton retrouvé, et Entrée agit. Les
  touches que WebView2 retenait parfois reviennent à la page.

## 0.33.1

### Ajouté

- Réglage GPU : « Mes profils » propose le dernier résultat d'Équilibre tant qu'il n'y est pas. « Enregistrer ce
  résultat » le garde avec ses images par seconde et sa validation de 15 minutes, même après avoir quitté l'assistant.

### Modifié

- Réglage GPU : à la fin de l'assistant, « Enregistrer dans Mes profils » vient juste après les choix pour garder le
  réglage, et l'écran confirme le nom du profil enregistré.
- Le socle commun des applis Aria passe à la 2.23.0 :
  - une page qui ne peut pas s'afficher le dit et se recharge, au lieu de rester vide ;
  - les Paramètres montrent le chemin du dossier des données et l'ouvrent dans l'Explorateur ;
  - le journal ne perd plus de ligne quand une mise à jour relance l'appli.

### Corrigé

- Désinstaller : le dialogue nomme aussi les profils GPU, les courbes de ventilation, les notes sur les incidents et les
  rapports parmi ce que « Supprimer aussi mes données » efface.

## 0.33.0

### Ajouté

- Espace disque : une nouvelle page montre ce qui prend la place sur tout le PC, un disque ou un dossier choisi, dossier
  par dossier, avec la taille des fichiers et la place qu'ils occupent vraiment. Lecture seule, sans les droits
  administrateur. L'analyse de tout le PC part à la première ouverture de la page ; une case des Paramètres l'empêche.
- Espace disque : une carte et un anneau montrent d'un coup d'œil ce qui pèse. Un élément choisi dans une vue se
  retrouve dans les autres.
- Espace disque : la liste des 1 000 plus gros fichiers, et ce que pèsent les types de fichiers et les tranches d'âge,
  pour toute l'analyse ou pour un dossier.
- Espace disque : des filtres laissent de côté des noms, des petits fichiers ou des fichiers récents.
- Espace disque : une recherche de fichiers et de dossiers par nom, taille, date de modification et type, dans toute
  l'analyse ou dans un dossier, avec des résultats triables.
- Un écran « en cours » : pendant une analyse, une recherche, un nettoyage ou une autre opération longue, l'appli
  s'assombrit derrière une carte qui dit ce qui se fait et depuis combien de temps. « Continuer en arrière-plan », ou
  Échap, rend l'appli sans rien arrêter. Un échec reste affiché avec sa raison jusqu'à « Fermer ».
- Réglage GPU : « Tester le banc d'essai », sur l'onglet Assistant, joue en environ deux minutes les contrôles de
  l'assistant sans changer aucun réglage de la carte, même quand l'appli n'est pas installée. Il dit si un problème vient
  du banc, du pilote ou du réglage de la carte, et donne un rapport à copier.

### Modifié

- Le socle commun des applis Aria passe à la 2.21.0 :
  - un antivirus ou une sauvegarde qui tient le fichier des réglages un instant ne les fait plus revenir à leur valeur
    d'usine ;
  - la fenêtre s'ouvre en entier dans l'écran, même agrandi ;
  - relancer l'exe d'une appli déjà ouverte ramène seulement sa fenêtre ;
  - au clavier, l'élément actif se voit et le menu de l'icône se parcourt ;
  - dans une petite fenêtre, le titre et les boutons d'un dialogue restent en vue ;
  - un fichier restauré depuis le Journal n'y laisse plus son nom ni son dossier.

### Corrigé

- Réglage GPU : quand Windows refuse de mettre le banc d'essai devant pour le rendu 3D, l'appli l'y met elle-même ;
  sinon, il se montre par-dessus et te demande un clic avant de mesurer. Il mesurait jusqu'ici derrière une autre
  fenêtre, et l'assistant refusait la mesure.

## 0.32.0

### Modifié

- Confidentialité : « Suggestions et astuces de Windows » ne demande plus les droits administrateur. La stratégie qui
  l'accompagnait devient un réglage à part, « Contenus d'autres éditeurs suggérés par Windows à la une », le seul des
  deux qui les demande. Une sauvegarde faite avant cette version se restaure toujours, en deux lignes.

### Corrigé

- Réglage GPU, sur un portable : l'assistant ne s'arrête plus dès son départ sur « Limite de puissance : non pris en
  charge par ce pilote ou cette carte ». Quand le pilote ne donne pas de limite logicielle, la limite de puissance est
  celle du portable (son mode de performance) : Aria ne la touche plus et règle seulement les fréquences.

## 0.31.2

### Modifié

- Mise à jour depuis la 0.30 : la 0.30 installe désormais la 0.31.2 toute seule, par deux zips joints à cette version.
- Le socle commun des applis Aria passe à la 2.16.4.

### Sécurité

- Quatre durcissements du socle commun : le dossier de travail de la copie élevée n'accepte plus de redirection posée
  sans droits, l'Explorateur de Windows est lancé par son chemin entier, un nom de périphérique de Windows n'est jamais
  un chemin accepté, et la bibliothèque de calcul des empreintes passe à une version corrigée.

## 0.31.1

### Modifié

- Mise à jour depuis la 0.30 : la 0.30 installe désormais la 0.31.1 toute seule, par deux zips joints à cette version.
- Le socle commun des applis Aria passe à la 2.16.3 et la bibliothèque Windows de l'appli à la version 0.101.

### Corrigé

- Désinstaller retire aussi la tâche planifiée du réglage GPU gardé au démarrage, sans qu'il faille d'abord
  « Revenir d'origine ».
- « Annuler » à la proposition d'installation ne laisse plus de dossier de données ni de profil de la fenêtre.
- Un zip lancé pendant qu'Aria Cockpit tourne dit de quitter l'appli ouverte d'abord, au lieu de réveiller son
  ancienne fenêtre sans rien installer.

### Sécurité

- Les tâches de la 0.30 (« Zone de notification », « Limite de charge ») ne sont retirées ou désactivées que si elles
  lancent bien la copie de la 0.30 rangée dans `C:\Program Files\Aria Cockpit` ; une tâche du même nom qui lance autre
  chose reste telle quelle.

## 0.31.0, le 17 décembre 2026

Notes complètes : [docs/releases/v0.31.0.md](docs/releases/v0.31.0.md).

### Ajouté

- Réglage GPU : l'assistant (Équilibre, Économie, Performance) a sa propre page, avec la frise des étapes, la mesure en
  direct, les résultats et une bulle d'information par étape ; le banc d'essai ne prend l'écran que pour le rendu 3D.
- Réglage GPU, onglet Ventilateur : courbes Calme, Équilibré, Intensif ou la tienne, tenues par un processus qui rend la
  main au pilote NVIDIA quand l'appli se ferme ou plante ; la courbe gardée repart à l'ouverture.
- Réglage GPU, Garde-fou : le réglage en place et une note par incident du pilote, et « Copier le rapport » pour une IA.
- Mises à jour : le pilote NVIDIA comparé au dernier Game Ready, le BIOS, Windows Update (avec historique) et les
  applications par winget.
- Nettoyage : les huit éléments de la 0.30, repris avec un rapport.
- Mise à jour depuis la 0.30 : elle installe la 0.31.0 toute seule, par deux zips joints pour cette version seulement.
- Démarrage avec Windows de la 0.30 : au premier lancement, l'appli propose de le reprendre ou de le retirer.
- Limite de charge de la 0.30 : si sa tâche est encore active, l'appli propose de la désactiver.
- Version console : `Aria-Cockpit.exe --console` (`--simulation`, `--restaurer`, `--aide`).

### Modifié

- Aria Cockpit est réécrit en Rust, Tauri et Svelte sur le socle commun des applis Aria : un seul exe, plus de runtime
  .NET, plus de zip « léger ». Les données de la 0.30 sont reprises sur place.
- Si la 0.30 avait réservé le dossier de données aux administrateurs, il est rendu à ton compte à la mise à jour, et les
  tâches de démarrage de la 0.30 sont alors désactivées.
- La fenêtre s'ouvre sans les droits administrateur : Windows demande ton accord à la première action qui en a besoin,
  et les réglages de ton compte vont dans ton compte même si un autre administrateur valide.
- Sur un portable Dell ou HP, la limite de charge de la batterie se lit avec les droits : « Lire la limite de charge »,
  dans Optimisation → Batterie, ou d'elle-même si l'accord a déjà été donné.
- Le banc d'essai remplit les écrans larges : ses FPS ne se comparent plus à ceux de la 0.30 sur un écran plus large que
  le 16:9.
- La limite de charge de la batterie n'est écrite que sur les portables Dell et HP ; pour ASUS et Lenovo, une note
  explique comment l'activer chez le fabricant.
- La fenêtre n'utilise plus le correcteur orthographique ni SmartScreen du moteur d'affichage, qui peuvent contacter
  Microsoft.
- Nouvelle icône, aux couleurs de la famille Aria : le A dans sa cartouche, avec trois curseurs.

### Sécurité

- Ce que l'appli fait avec les droits administrateur est durci : le nettoyage et le journal du réglage GPU ne se fient
  plus à ce qu'un autre programme peut modifier dans ton profil.
- Aria Cockpit s'installe désormais dans `C:\Program Files\Aria-Cockpit`, et non plus dans le dossier de
  l'utilisateur. Si tu as la 0.30.0, mets à jour et accepte le déplacement.

### Retiré

- La page « Analyse de performance » et la page « Rapports » : les rapports restent dans
  `%USERPROFILE%\.Aria-Cockpit\Rapports`.

## 0.30.1, le 10 décembre 2026

Notes complètes : [docs/releases/v0.30.1.md](docs/releases/v0.30.1.md).

- Sécurité : Aria Cockpit s'installe désormais dans `C:\Program Files\Aria-Cockpit`, et non plus dans le dossier de
  l'utilisateur. La mise à jour est vérifiée et préparée à côté du programme. Mets à jour, puis accepte le déplacement.

## 0.30.0, le 8 décembre 2026

Notes complètes : [docs/releases/v0.30.0.md](docs/releases/v0.30.0.md).

- Dépendances : `System.Diagnostics.EventLog`, `System.Diagnostics.PerformanceCounter` et `System.Management` passent
  en 11.0.0 (paquets qui visent toujours .NET 10). `THIRD-PARTY-NOTICES.txt` liste désormais tous les paquets intégrés
  à `Aria-Cockpit.exe`, dont ceux qui viennent du cœur commun.
- Optimisation > Windows : réglage « Pilotes livrés par Windows Update », décoché. Stratégie officielle qui empêche
  Windows Update de remplacer les pilotes, dont celui de la carte graphique ; les autres pilotes ne sont alors plus mis
  à jour par Windows Update non plus.
- Confidentialité : quatre réglages cochés (mises en avant de la recherche, recherche dans les contenus en ligne, envoi
  de la frappe et de l'écriture manuscrite à Microsoft, assistance à distance) et un décoché (échange de mises à jour
  avec d'autres PC). Tous écrivent des stratégies documentées par Microsoft et se restaurent. L'apprentissage
  automatique de la saisie est laissé de côté : sa stratégie supprime les mots appris, sans retour possible.
- Nettoyage : nouvel élément « Miniatures de l'Explorateur », décoché, vidé par Nettoyage de disque.
- Démarrage : les applications du Microsoft Store qui se lancent à l'ouverture de session sont listées (par exemple
  « Intel® Graphics Software »), avec leur nom et leur éditeur, et se désactivent comme les autres. Windows note leur
  état à un emplacement du registre que Microsoft ne documente pas : Aria y écrit ce qu'y écrivent les Paramètres de
  Windows. Une application notée « activée » mais jamais ouverte s'affiche « Désactivé », comme dans Windows, qui ne
  la lance qu'après une première ouverture ; une tâche imposée par une stratégie n'est pas listée. Discord s'affiche
  « Discord », et non plus « Update » : derrière un lanceur Squirrel, le nom et l'éditeur sont ceux du programme lancé.
- Confidentialité : trois réglages de plus, cochés. « Installation automatique d'applications suggérées » empêche
  Windows de réinstaller de lui-même des applications retirées dans « Applications » ; « Écrans Terminons la
  configuration et de bienvenue » ; « Rappels de compte Microsoft (menu Démarrer) et bandeaux OneDrive (Explorateur) ».
  Ils écrivent des options que Microsoft ne documente pas, et se restaurent comme les autres.
- Nettoyage : nouvel élément « Caches de shaders anciens (plus de 30 jours) », décoché, qui garde les caches récents ;
  les rapports de blocage du pilote graphique (`LiveKernelReports`) rejoignent les rapports de plantage ; l'âge d'un
  fichier est désormais la plus récente de sa création et de sa modification, pour ne plus supprimer un fichier sorti le
  jour même d'une archive avec une vieille date. Des caches cochés ensemble ne sont comptés qu'une fois dans le total.
- Optimisation > Windows : réglage « Veille prolongée et démarrage rapide », décoché, réservé aux PC fixes. Il libère le
  fichier `hiberfil.sys` (25 Go sur un PC à 64 Go de mémoire) par `powercfg`, et se restaure.
- Mode faible latence : le texte du réglage parle maintenant du nombre d'images en attente (« Une image en attente »), et
  non d'un mode « Activé ». L'application NVIDIA range son interrupteur « Mode de faible latence » dans des réglages que
  l'API ne montre pas : elle peut afficher « Désactivé » alors que le nombre d'images en attente vaut 1. Le comportement
  du réglage n'a pas changé.
- Réglage « G-SYNC » dans Optimisation > NVIDIA : il rallume un G-SYNC coupé dans le pilote (réglage `VRR_MODE` publié par
  NVIDIA, valable aussi pour G-SYNC Compatible, c'est-à-dire FreeSync), en mode plein écran, avec la confirmation, la
  sauvegarde et la restauration habituelles. Décoché d'office ; un G-SYNC déjà actif n'est pas touché. Le README disait à
  tort que G-SYNC était absent de l'API officielle, et le diagnostic renvoie maintenant vers ce réglage.
- Contrôle des transitions : la carte passe du repos à des rafales de calcul vérifié à 5, 20, 50 et 100 % de charge, et la
  mémoire écrite avant chaque repos est relue après chaque phase. Un test soutenu à pleine charge ne traverse jamais les
  états bas de la carte, où un décalage mémoire ou un undervolt peut faire fauter une carte qui tient à pleine charge. Il
  relève l'état de la carte par NVML pour prouver qu'elle a bougé : presque immobile ou illisible, le verdict est
  « à surveiller », jamais « réussi ». Il s'ajoute à chaque validation de 15 minutes (2 minutes, toutes les cartes) et se
  lance à la main avec `Aria-Bench.exe --transitions` (`--auto-controle` pour vérifier que le test voit les erreurs).
- Contrôle des cœurs Tensor : calcul INT8 sur les cœurs Tensor (API CUDA du pilote, noyau PTX embarqué, rien à installer
  de plus), chaque résultat comparé au calcul exact fait sur le processeur. Il s'ajoute à la validation de 15 minutes
  des cartes RTX, avant le calcul vérifié et la mémoire, et se lance à la main avec `Aria-Bench.exe --tenseurs`
  (`--auto-controle` pour vérifier que le test voit bien les erreurs). Impossible sur la machine (pilote sans CUDA,
  carte avant Turing) : « non testé » dans le rapport, sans juger le palier. Ne couvre que le mode INT8.

## 0.29.1, le 13 novembre 2026

Notes complètes : [docs/releases/v0.29.1.md](docs/releases/v0.29.1.md).

- Installation par l'exe : la fenêtre se ferme d'elle-même une fois la copie terminée. Dans la 0.29.0, elle restait sur
  « Copie en cours… » alors que les fichiers étaient en place, et Aria ne se relançait pas depuis son dossier.
- README et notes : le zip se décompresse d'abord ; lancé depuis son aperçu, l'exe est seul, sans le banc d'essai.

## 0.29.0, le 13 novembre 2026

Notes complètes : [docs/releases/v0.29.0.md](docs/releases/v0.29.0.md).

- Installation par l'exe : lancé hors de son dossier, l'exe propose de se ranger dans `.Aria-Cockpit\programme`
  avec son banc d'essai, et de créer un raccourci sur le Bureau (case décochée d'office). La proposition se coupe dans
  Paramètres, ou avec `--portable`. L'installation vérifie les droits du dossier et refuse si un programme sans droits
  pouvait le modifier.
- Paramètres, carte « Installation » : état de l'installation, case pour remettre la proposition, création, mise à jour
  et retrait du raccourci du Bureau.
- Fond animé : le faisceau monte jusqu'en haut de la fenêtre, derrière la barre de titre, au lieu de s'arrêter
  sous elle avec un bord coupé net.

## 0.28.0, le 13 novembre 2026

Notes complètes : [docs/releases/v0.28.0.md](docs/releases/v0.28.0.md).

- Menu latéral à gauche, à la place de la barre d'onglets du haut. « Paramètres » y est écrit en toutes lettres.
- Panneaux à coins coupés, avec un fin liseré cyan, sans halo. Un panneau d'alerte garde sa couleur.
- Boutons : le secondaire passe en contour cyan, et un niveau discret apparaît pour annuler, fermer ou remettre à plus tard.
- Le cyan marque ce qui est actif : la catégorie choisie dans Optimisation et Restauration.
- Icône de notification : une seule pastille à la fois (orange, cyan, bleue). La pastille jaune devient orange ; la bleue signale une mise à jour d'Aria.
- Menu de l'icône en blocs titrés, avec « Voir la mise à jour » quand une version est disponible, et « Paramètres ».

## 0.27.0, le 13 novembre 2026

Notes complètes : [docs/releases/v0.27.0.md](docs/releases/v0.27.0.md).

- Fond animé : un faisceau balaie la fenêtre et allume des points tirés au hasard. Il se règle dans les Paramètres (affichage, vitesse, nombre de points) et s'arrête quand la fenêtre est rangée ou réduite.
- Panneaux opaques, pour que le texte reste lisible au-dessus du fond.
- Fiche projet (`docs/FICHE.md`) et section « Limites à connaître » du README.
- Les réglages de l'appli sont dans `reglages.json`. L'ancien `parametres.json` est copié une fois, puis laissé tel quel.
- `journal.json` garde les 500 dernières opérations : date, type, bilan et rapport correspondant. Les rapports restent où ils sont.
- Les fichiers de travail (banc d'essai, lecture de NVIDIA App, création de tâche) vont dans `cache\`, dans le dossier des données, et plus dans le dossier temporaire de Windows.
- Mise à jour d'Aria Cockpit : le bandeau ouvre une fenêtre qui montre ce qui change, télécharge la nouvelle version sur demande et contrôle sa taille et son empreinte SHA-256. Un fichier différent de celui de la release est supprimé.
- « Installer et relancer » met la version en cours de côté dans `Sauvegardes\versions`, remplace les exes et relance Aria. Si une étape échoue, tout est remis comme avant. Une seule version est gardée, la précédente.
- Release : un tag `vX.Y.Z` poussé déclenche les tests, la fabrication des deux zips et leur attestation de provenance, puis une release en brouillon, à relire et à publier à la main. Les notes de chaque version sont dans `docs/releases/`. `tools\empaqueter.ps1` fabrique les mêmes zips sur son PC.
- Paramètres, carte « Mises à jour d'Aria Cockpit » : décocher la recherche au lancement, chercher à la main, revenir à la version gardée.
