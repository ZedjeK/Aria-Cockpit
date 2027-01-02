# Fiche projet : Aria Cockpit

Ce que cette appli a de propre. À relire avant toute modification, et à tenir à
jour quand l'appli change.

| | |
| --- | --- |
| Nom | Aria Cockpit (dépôt et exe : `Aria-Cockpit`) |
| Promesse | Le tableau de bord de ton PC de jeu : il analyse le matériel, surveille la carte graphique et propose les bons réglages Windows et NVIDIA. |
| Topics GitHub | `nvidia` `undervolting` `diagnostic` `benchmark` `windows-11` |
| Capture du README | page « Mon PC » (`docs/capture.png`) ; flouter le nom de l'ordinateur et les numéros de série |
| Symbole de la cartouche | trois curseurs (`docs/symbole.svg`) |
| Fond animé | balayage horizontal : un faisceau traverse la zone des pages et allume des points orange ; position et nombre aléatoires, 2 à 5 par défaut, vitesse normale |
| Stack | Rust, Tauri 2, Svelte 5 (TypeScript) |
| Socle | la version épinglée dans `appli/Cargo.toml` et `interface/package.json` |
| Modules en option | `droits` (appli élevée en permanence) ; `fichiers` (choix du dossier à analyser, page Espace disque) ; `corbeille` (ce que la personne coche dans cette page) |
| Moteurs et modèles | aucun |
| Droits administrateur | oui, « en permanence » (décisions 0017, 0018 et 0019) : interface sans droits, processus élevé à liste fermée (voir « Ce que fait le processus élevé ») |
| Démarrage automatique | oui, désactivé par défaut |
| Installation | dans `%USERPROFILE%\.Aria-Cockpit\programme`, comme toute appli Aria (décision 0008) ; dans `%ProgramFiles%\Aria-Cockpit` si les droits administrateur sont « en permanence » (décision 0017) |
| Version console | `Aria-Cockpit.exe --console` : le même exe, sans fenêtre (diagnostic, réglages, restauration), pour régler le PC dans un terminal ; elle ouvre sa propre console et suit les mêmes sauvegardes et le même point de restauration ; pour régler ou restaurer, elle se relance avec les droits |
| Port local (interface web) | aucun |
| Données de l'utilisateur | `%USERPROFILE%\.Aria-Cockpit`, traité comme non fiable ; secrètes : aucune |
| Écritures hors du dossier de données | voir la liste ci-dessous |
| Données reprises d'une ancienne version | version C# (0.30 et avant), même dossier, reprise sur place : réglages et journal ; profils, courbes, sauvegardes et rapports restent à leur place |
| Connexions sortantes | voir la liste ci-dessous |
| Composants tiers embarqués | Tauri, Svelte, polices Space Grotesk et IBM Plex Mono, crates Rust de `Cargo.lock` (détail : `LICENCES-TIERS.txt`) ; table des cartes NVIDIA (lot 4) |
| Réussite de la v0.1 | sans objet : l'appli a dépassé la 0.1 |
| Prochaine version : objectif | 0.34.0 : depuis la page « Espace disque », mettre à la corbeille ce que l'utilisateur a coché et trouver les doublons, sans qu'aucun fichier ne parte pour de bon ni que la dernière copie connue d'un doublon ne parte — vérifié le 29 décembre 2026 dans Windows Sandbox ; non vérifié sur un vrai PC bien rempli, ni avec un vrai fichier OneDrive. 0.33.0 : une page « Espace disque » en lecture seule, qui donne les mêmes totaux, listes et recherches qu'Aria-Scope 0.6.0 — vérifié le 23 décembre 2026 dans Windows Sandbox sur un dossier figé : écart nul ; durée d'analyse d'un disque entier non tranchée (24 décembre, disque C: du bac, trois tours : Aria-Scope 62, 89 et 42 s, Cockpit 76, 123 et 42 s ; le même moteur, au même réglage, y varie de 29 à 137 s) : à comparer sur un vrai PC |
| Non-objectifs | pas de réglage par jeu ni de FPS mesurés en jeu ; BIOS jamais mis à jour, aucun de ses réglages écrit hormis la limite de charge Dell et HP ; pas de ray tracing ni de DLSS ; pas de déverrouillage de la tension ou de la puissance du GPU |
| Plateformes | Windows 11 x64 ; carte NVIDIA pour le réglage GPU et le banc |
| Budget | plafonds fixés d'après la recette de la 0.31.0, mesurée dans Windows Sandbox (compare seulement à une mesure du bac, jamais à celle d'un poste) : exe de 10 Mo au plus (7,7 Mo mesurés) ; mémoire au repos de 200 Mo au plus, processus WebView2 compris (130 Mo mesurés, 8 processus) ; ouverture en 6 s au plus (1,7 à 4,3 s mesurées) ; processeur de 0,5 % au plus fenêtre cachée (0,13 % mesuré) ; analyse de l'espace disque : 200 Mo de plus au plus pour un million de fichiers (mesuré hors de l'appli sur un poste, 1,04 million de fichiers et 431 000 dossiers : 76 Mo gardés, pointe de 133 Mo, 7 s dossiers déjà en mémoire et 46 s à froid), rendus après 15 minutes fenêtre cachée |

## Ce que fait le processus élevé

L'interface garde les sauvegardes, les fichiers et le journal. Le processus élevé, lancé après l'accord de Windows et
arrêté avec elle, n'a que ces opérations et revérifie chaque valeur :

| Opération | Ce qu'il fait | Ce qu'il reçoit |
| --- | --- | --- |
| `reglages` | applique les réglages qui demandent les droits, après un point de restauration | identifiants du catalogue et valeurs qu'il reconnaît |
| `point-de-restauration` | crée un point de restauration | un nom court qui commence par « Aria Cockpit - » |
| `carte-reglage` | pose puissance et fréquences de la carte | des valeurs dans les bornes d'Aria, ou celles trouvées au départ |
| `carte-tache` | crée ou retire la tâche du réglage GPU (la retire aussi à la désinstallation, sans carte NVIDIA) | oui ou non |
| `bios` | redémarre sur le BIOS | rien |
| `demarrage-0-30` | remplace la tâche de démarrage de la 0.30, seulement si elle existe | oui ou non |
| `limite-0-30` | désactive la tâche « Limite de charge » de la 0.30 | rien |
| `maj-windows`, `maj-applis` | installe les mises à jour cochées, retrouvées par une nouvelle recherche | leurs identifiants |
| `nettoyage-windows` | nettoie, sous le dossier de Windows seulement | les éléments cochés |
| `travail-suivre`, `travail-annuler` | dit où en est un travail, ou l'arrête | rien |
| `ventilation-demarrer`, `-suivre`, `-arreter`, `-rendre` | tient la courbe, la relit, rend la main au pilote | de 2 à 6 points vérifiés |
| `limite-de-charge` | lit la limite de charge du BIOS Dell ou HP, sans rien écrire | rien |

Un lancement à part, `--reprendre-les-droits`, avec l'accord de Windows, sert une seule fois après la 0.30 : elle
réservait `%USERPROFILE%\.Aria-Cockpit` aux administrateurs. L'écriture est rendue au compte, sur ce seul dossier s'il
porte ce verrou, et les tâches de la 0.30 qui le reliraient avec les droits sont désactivées.

Les réglages de l'utilisateur, le profil NVIDIA et la part du compte du nettoyage sont faits par l'interface, sans
droits. La mise à la corbeille de la page Espace disque aussi : le processus élevé n'y a aucune part, et n'a reçu aucune
opération pour elle. L'installation, la mise à jour et « Démarrer avec Windows » passent par les copies élevées du socle.

## Écritures hors du dossier de données

Celles que la version C# faisait et que la migration reprend, lot par lot :

- `%ProgramFiles%\Aria-Cockpit` : l'appli installée, les versions gardées et le travail des mises à jour.
- Le raccourci du Bureau de l'utilisateur, sur demande.
- Page Espace disque : les fichiers et les dossiers que l'utilisateur a cochés partent à la corbeille de Windows, après un
  aperçu et son accord (module `corbeille`, décision 0023). Le code n'accepte que des éléments de l'analyse et les revérifie
  juste avant ; `appli/src/protege.rs` refuse Windows, les programmes, `ProgramData`, le démarrage et la récupération, les
  autres comptes, les données des applis Aria, les dossiers personnels eux-mêmes et tout dossier qui en contient un. Un
  doublon trouvé par la page ne part que si une autre copie, relue en entier et tenue ouverte, reste
  (`appli/src/doublons.rs`). Le journal compte les éléments, sans les nommer.
- Reprise de la 0.30, une fois : les droits du dossier de données sont rendus à l'utilisateur, et les tâches « Zone de
  notification », « Limite de charge » et, si elle lance un autre exe, « Profil GPU » sont désactivées.
- Tâches planifiées, créées et supprimées à la demande : démarrage avec Windows, réglage GPU au démarrage (lot 7). La
  désinstallation retire les deux : celle du réglage GPU par l'étape « Tâche « Profil GPU » », qui ne demande rien à
  Windows quand elle n'existe pas.
- Reprise de la 0.30, une fois : la tâche « Aria Cockpit\Zone de notification » est retirée après un Oui ou un Non de
  l'utilisateur, par le processus élevé (et remplacée sur un Oui) ; après sa mise à jour par la 0.30, l'appli écrit
  `fichiers.txt` et `BUILDINFO.txt` dans son dossier et retire le témoin `Aria-Bench.exe`.
- Reprise de la 0.30 : si la tâche « Aria Cockpit\Limite de charge » est encore active, l'appli demande à
  l'utilisateur s'il veut la désactiver. Sur un Oui, le processus élevé la désactive ; sur un Non, la réponse est
  retenue dans `limite-0.30-gardee`, dans le dossier de données.
- Limite de charge de la batterie, sur les portables Dell et HP : un réglage du BIOS, par l'interface WMI du
  fabricant (lot 5). Les méthodes ASUS et Lenovo de la 0.30 ne sont pas reprises.
- Profil global du pilote NVIDIA et plage dynamique des écrans, après sauvegarde (lot 6).
- Réglage de la carte graphique (puissance, fréquences) par NVML, après sauvegarde (lot 7), à la main ou par
  l'assistant (lot 8), dont les paliers d'essai ne sont jamais reposés au démarrage.
- Ventilateurs de la carte : vitesse imposée par NVML tant qu'une courbe tourne, rendue au pilote NVIDIA quand on l'arrête,
  quand l'appli se ferme ou plante (lot 9). La courbe tourne dans un processus du même exe (`--ventilation`),
  lancé par le processus élevé depuis l'exe installé seulement ; `ventilateur.json` et `ventilateur-profils.json` gardent la courbe choisie et
  les courbes enregistrées.
- Programmes au démarrage désactivés ou réactivés, là où Windows le note ; applications préinstallées retirées du
  compte, sur demande (lot 5).
- Registre de la machine et de l'utilisateur : les réglages que l'appli applique, après sauvegarde (lot 5).
- Services Windows : type de démarrage de services existants, après sauvegarde ; aucun service créé (lot 5).
- Veille prolongée (PC fixe, sur demande) coupée par `powercfg` ; point de restauration Windows (lot 5).
- Mises à jour de Windows (agent Windows Update de Windows) et des applications (winget, lancé depuis le paquet de
  Windows qui le contient), cochées une à une, après un point de restauration Windows (lot 10).
- Fichiers temporaires, caches de shaders, rapports de plantage et cache d'Optimisation de la distribution supprimés par
  le nettoyage, après confirmation, jamais à travers un lien (lot 10). Windows lui-même fait le reste : DISM
  (`/StartComponentCleanup`, sans `/ResetBase`) et Nettoyage de disque, pour `Windows.old` et les miniatures, avec un
  profil réservé (`StateFlags6060` sous `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches`),
  posé puis retiré. Un rapport texte est rangé dans `Rapports`.

## Connexions sortantes

- `api.github.com`, puis `github.com` et son hôte de téléchargement : nouvelle version de l'appli, cherchée au
  lancement, puis une fois par jour tant que l'appli reste ouverte (socle ; la recherche se décoche).
- `gfwsl.geforce.com` : dernière version du pilote NVIDIA (lot 4).
- `raw.githubusercontent.com` : table des cartes NVIDIA, tenue par un dépôt tiers, avec une copie embarquée (lot 4).
- `www.google.com`, `www.nvidia.com`, `us.download.nvidia.com`, `uk.download.nvidia.com`, `support.microsoft.com`, `go.microsoft.com` et `learn.microsoft.com` : pages ouvertes dans le
  navigateur, sur un clic (recherche d'un BIOS, notes et téléchargement d'un pilote, article d'une mise à jour) ; aucune
  requête de l'appli, c'est le navigateur qui les charge.
- Windows Update et winget : appelés par Windows, à la demande (lot 10).
