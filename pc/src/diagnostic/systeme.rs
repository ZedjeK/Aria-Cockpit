//! Le micrologiciel, le processeur, les protections, le stockage, le réseau et l'état de Windows.

use super::{Constat, Contexte, Gravite, date_fr, jours};
use crate::charge::{POURQUOI, conseil};
use crate::profil::{Bus, Demarrage, Disque, GenreReseau, Support};
use crate::resume::{debit, sante};

/// Microcode Intel recommandé, et premier correctif complet du défaut « Vmin Shift ».
const RECOMMANDE: u32 = 0x12F;
const PREMIER_CORRECTIF: u32 = 0x12B;
/// Puce Raptor Lake (CPUID modèle 0xB7), seule touchée.
const RAPTOR_LAKE: u32 = 183;
/// Au-delà, au moins une série de correctifs mensuels a été manquée.
const JOURS_SANS_CORRECTIF: i64 = 45;
/// Température d'alerte d'un SSD qui n'annonce pas la sienne.
const SSD_CHAUD: u32 = 75;

/// Core i5, i7 ou i9 de 13e ou 14e génération pour PC fixe (sans suffixe, ou K, KF, KS, F) ; les portables (H, HX,
/// P, U) et les versions basse consommation (T) ne sont pas touchés.
fn processeur_touche(nom: &str) -> bool {
    nom.split_whitespace().any(|mot| {
        let mot = mot.to_ascii_uppercase();
        let Some((serie, modele)) = mot.split_once('-') else {
            return false;
        };
        let chiffres: String = modele.chars().take_while(char::is_ascii_digit).collect();
        let suffixe = modele.get(chiffres.len()..).unwrap_or_default();
        matches!(serie, "I5" | "I7" | "I9")
            && chiffres.len() == 5
            && (chiffres.starts_with("13") || chiffres.starts_with("14"))
            && matches!(suffixe, "" | "K" | "KF" | "KS" | "F")
    })
}

pub(super) fn microcode(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    const CONTEXTE: &str = "Les Core i5, i7 et i9 de 13e et 14e génération pour PC fixe peuvent devenir instables puis s'abîmer (« Vmin Shift »). Intel corrige le problème par le microcode, livré avec les mises à jour du BIOS.";
    let processeur = &contexte.profil.processeur;
    if !processeur_touche(&processeur.nom) || processeur.modele_cpuid.is_some_and(|m| m != RAPTOR_LAKE) {
        return;
    }
    let etapes = [
        contexte.bios.marque.update_tool.clone(),
        "Puis, dans le BIOS : charger le profil « Intel Default Settings ».".to_owned(),
    ];
    let constat =
        |gravite, titre: String, detail: String| Constat::nouveau("cpu.microcode", gravite, titre, detail);
    constats.push(match processeur.microcode {
        None => constat(
            Gravite::Info,
            "Microcode du processeur illisible".to_owned(),
            format!("{CONTEXTE} Aria n'a pas pu lire la version installée."),
        )
        .conseil("Vérifier que le BIOS est à jour : la note de version doit mentionner le microcode 0x12F ou plus récent.")
        .etapes(etapes),
        Some(m) if m < PREMIER_CORRECTIF => constat(
            Gravite::Critique,
            format!("Microcode 0x{m:X} : correctif d'instabilité Intel absent"),
            format!("{CONTEXTE} Le microcode installé est antérieur au premier correctif complet (0x{PREMIER_CORRECTIF:X})."),
        )
        .conseil(format!("Mettre à jour le BIOS vers une version contenant le microcode 0x{RECOMMANDE:X} ou plus récent, puis charger le profil Intel Default Settings. Ne jamais couper le courant pendant la mise à jour."))
        .etapes(etapes)
        .dans_le_bios(),
        Some(m) if m < RECOMMANDE => constat(
            Gravite::Info,
            format!("Microcode 0x{m:X} : un correctif plus récent existe"),
            format!("{CONTEXTE} Ta version contient le correctif principal ; Intel recommande désormais 0x{RECOMMANDE:X} ou plus (il améliore la stabilité des PC allumés longtemps à faible charge)."),
        )
        .conseil("Installer la dernière version du BIOS si elle contient le microcode 0x12F ou plus récent.")
        .etapes(etapes),
        Some(m) => constat(
            Gravite::Conforme,
            format!("Microcode 0x{m:X} à jour"),
            "Correctif d'instabilité Intel des 13e et 14e générations installé.".to_owned(),
        ),
    });
}

pub(super) fn mode_de_demarrage(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    match contexte.profil.micrologiciel.demarrage {
        Demarrage::Uefi => constats.push(Constat::nouveau(
            "firmware.boot",
            Gravite::Conforme,
            "Démarrage en mode UEFI",
            "Mode moderne, requis pour le Resizable BAR et le Secure Boot.",
        )),
        Demarrage::Ancien => constats.push(
            Constat::nouveau(
                "firmware.boot",
                Gravite::Attention,
                "Windows démarre en ancien mode (Legacy/CSM)",
                "Ce mode empêche le Resizable BAR et le Secure Boot (exigé par certains anti-triches).",
            )
            .conseil("Ne pas désactiver le CSM dans le BIOS tant que le disque n'est pas converti : Windows ne démarrerait plus. Conversion possible avec l'outil officiel Microsoft MBR2GPT, après sauvegarde."),
        ),
        Demarrage::Inconnu => {}
    }
}

pub(super) fn securite(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let etat = &contexte.profil.micrologiciel;
    if etat.secure_boot == Some(false) && etat.demarrage == Demarrage::Uefi {
        constats.push(
            Constat::nouveau(
                "firmware.secureboot",
                Gravite::Info,
                "Secure Boot désactivé",
                "Exigé par certains anti-triches (par exemple Valorant ou Battlefield 6). Inutile sinon pour les performances.",
            )
            .conseil("À activer si un jeu le demande. Sur certaines cartes, il faut d'abord restaurer les clés par défaut (« Install default Secure Boot keys »).")
            .etapes(contexte.bios.etapes("secure_boot"))
            .dans_le_bios(),
        );
    } else if etat.secure_boot == Some(true) {
        constats.push(Constat::nouveau(
            "firmware.secureboot",
            Gravite::Conforme,
            "Secure Boot actif",
            "",
        ));
    }
    if etat.tpm_pret == Some(false) {
        constats.push(
            Constat::nouveau(
                "firmware.tpm",
                Gravite::Info,
                "TPM absent ou désactivé",
                "Requis par Windows 11 et par certains anti-triches.",
            )
            .conseil("Activer le TPM intégré au processeur dans le BIOS.")
            .etapes(contexte.etapes_de_la_plateforme("tpm"))
            .dans_le_bios(),
        );
    } else if etat.tpm_pret == Some(true) {
        let version = etat.tpm_version.as_deref().unwrap_or_default();
        constats.push(Constat::nouveau(
            "firmware.tpm",
            Gravite::Conforme,
            format!("TPM {version} actif").replace("  ", " "),
            "",
        ));
    }
    // Jamais modifiée par Aria : simple information.
    match etat.integrite_memoire {
        Some(true) => constats.push(Constat::nouveau(
            "security.hvci",
            Gravite::Conforme,
            "Intégrité de la mémoire activée",
            "Protection importante contre les logiciels malveillants. Impact en jeu généralement faible sur les processeurs récents : Aria la conserve.",
        )),
        Some(false) => constats.push(
            Constat::nouveau(
                "security.hvci",
                Gravite::Info,
                "Intégrité de la mémoire désactivée",
                "Cette protection bloque des pilotes malveillants. Son impact en jeu est généralement faible sur les processeurs récents.",
            )
            .conseil("Conseillé de la réactiver : Sécurité Windows → Sécurité de l'appareil → Isolation du noyau."),
        ),
        None => {}
    }
}

pub(super) fn pare_feu(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let protections = &contexte.profil.protections;
    if protections.pare_feu.is_empty() {
        return;
    }
    let coupes: Vec<String> = protections
        .pare_feu
        .iter()
        .filter(|p| !p.actif)
        .map(|p| p.nom.to_lowercase())
        .collect();
    let constat = |gravite, titre: String, detail: String| {
        Constat::nouveau("security.firewall", gravite, titre, detail)
    };
    let liste = coupes.join(", ");
    constats.push(match &protections.pare_feu_tiers {
        _ if coupes.is_empty() => constat(
            Gravite::Conforme,
            "Pare-feu Windows actif".to_owned(),
            "Actif sur les profils domaine, privé et public.".to_owned(),
        ),
        // Un autre pare-feu déclaré à Windows prend le relais : Windows coupe alors le sien.
        Some(tiers) => constat(
            Gravite::Info,
            format!("Pare-feu géré par {tiers}"),
            format!("Le pare-feu Windows est coupé (profil {liste}) : {tiers} protège le PC à sa place."),
        ),
        None => constat(
            Gravite::Attention,
            format!("Pare-feu Windows désactivé (profil {liste})"),
            "Sans pare-feu, le PC accepte les connexions entrantes du réseau auquel il est relié, y compris sur un réseau public (hôtel, gare, LAN party).".to_owned(),
        )
        .conseil("Sécurité Windows → Pare-feu et protection du réseau : activer le pare-feu pour chaque profil. Les jeux qui en ont besoin demandent eux-mêmes l'autorisation au premier lancement."),
    });
}

pub(super) fn correctifs(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    // Historique non lu : rien à dire. Lu mais vide : la date est inconnue.
    let Some(historique) = &contexte.profil.protections.correctifs else {
        return;
    };
    let constat =
        |gravite, titre: String, detail: String| Constat::nouveau("security.patches", gravite, titre, detail);
    let Some(dernier) = historique.dernier else {
        constats.push(
            constat(
                Gravite::Info,
                "Date du dernier correctif Windows inconnue".to_owned(),
                "L'historique de Windows Update n'indique aucune installation réussie.".to_owned(),
            )
            .conseil("Lancer une recherche depuis Windows Update."),
        );
        return;
    };
    let age = jours(dernier, contexte.aujourd_hui);
    let quand = format!("Dernière installation le {}", date_fr(dernier));
    constats.push(if age > JOURS_SANS_CORRECTIF {
        constat(
            Gravite::Attention,
            format!("Correctifs Windows en retard ({age} jours)"),
            format!("{quand}. Microsoft publie les correctifs de sécurité chaque mois : au moins une série a été manquée."),
        )
        .conseil("Installer les mises à jour depuis Windows Update, puis redémarrer.")
    } else {
        let pluriel = if age > 1 { "s" } else { "" };
        constat(
            Gravite::Conforme,
            "Correctifs Windows à jour".to_owned(),
            format!("{quand} (il y a {age} jour{pluriel})."),
        )
    });
}

pub(super) fn processeur(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let cpu = &contexte.profil.processeur;
    if cpu.coeurs > 0 && cpu.fils == cpu.coeurs {
        constats.push(
            Constat::nouveau(
                "cpu.smt",
                Gravite::Info,
                "Un seul thread par cœur",
                format!("{} cœurs / {} threads. Certains modèles n'ont pas de SMT/Hyper-Threading (ex. Core Ultra 200S) ; si le tien en dispose, il est désactivé dans le BIOS.", cpu.coeurs, cpu.fils),
            )
            .conseil("Vérifier la fiche du processeur, puis l'activer si disponible.")
            .etapes(contexte.etapes_de_la_plateforme("smt")),
        );
    }
    if contexte.profil.micrologiciel.virtualisation == Some(false) {
        constats.push(
            Constat::nouveau(
                "cpu.virtualization",
                Gravite::Info,
                "Virtualisation désactivée",
                "Sans effet sur les jeux. Utile seulement pour WSL, les émulateurs Android ou les machines virtuelles.",
            )
            .conseil("À activer uniquement si tu en as besoin.")
            .etapes(contexte.etapes_de_la_plateforme("virtualization")),
        );
    }
}

pub(super) fn version_du_bios(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let carte = &contexte.profil.carte_mere;
    let Some(date) = carte.bios_date else {
        return;
    };
    let titre = format!("BIOS {} du {}", carte.bios_version, date_fr(date));
    let modele = format!("{} {}", carte.fabricant, carte.produit);
    constats.push(if jours(date, contexte.aujourd_hui) > 730 {
        Constat::nouveau(
            "bios.version",
            Gravite::Info,
            format!("{titre} (plus de 2 ans)"),
            format!("Carte mère : {modele}. Les mises à jour améliorent souvent la compatibilité mémoire (XMP/EXPO) et la stabilité."),
        )
        .conseil(format!("Comparer avec la dernière version sur la page support de la {}. Ne jamais couper le courant pendant une mise à jour.", carte.produit))
        .etapes([contexte.bios.marque.update_tool.clone()])
    } else {
        Constat::nouveau("bios.version", Gravite::Conforme, titre, format!("Carte mère : {modele}."))
    });
}

fn nom_du_ssd(disque: &Disque) -> String {
    if disque.lettres.is_empty() {
        return format!("SSD {}", disque.modele);
    }
    let lettres: Vec<String> = disque.lettres.iter().map(|l| format!("{l}:")).collect();
    format!("SSD {}", lettres.join(" "))
}

pub(super) fn ssd(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    for disque in &contexte.profil.disques {
        if (disque.support != Support::Ssd && disque.bus != Bus::Nvme)
            || (disque.usure_pourcent.is_none() && disque.temperature.is_none())
        {
            continue;
        }
        let nom = nom_du_ssd(disque);
        let faits = format!("{} · {}", disque.modele, sante(disque));
        let seuil = disque.temperature_max.unwrap_or(SSD_CHAUD);
        let constat = match (disque.usure_pourcent, disque.temperature) {
            (Some(usure), _) if usure >= 90 => Constat::nouveau(
                "ssd.wear",
                Gravite::Critique,
                format!("{nom} en fin de vie (usure {usure} %)"),
                format!("{faits}. Au-delà de 100 %, le fabricant ne garantit plus la fiabilité."),
            )
            .conseil("Sauvegarder les données importantes dès maintenant et prévoir le remplacement du SSD."),
            (Some(usure), _) if usure >= 70 => Constat::nouveau(
                "ssd.wear",
                Gravite::Attention,
                format!("{nom} : usure avancée ({usure} %)"),
                format!("{faits}."),
            )
            .conseil("Vérifier que les sauvegardes sont à jour et surveiller l'évolution."),
            (_, Some(chaud)) if chaud >= seuil => {
                let limite = disque.temperature_max.map_or_else(
                    || "Au-delà de 75-80 °C, un SSD ralentit pour se protéger.".to_owned(),
                    |max| format!("Le disque indique {max} °C comme température maximale normale : au-delà, il ralentit pour se protéger."),
                );
                Constat::nouveau(
                    "ssd.temperature",
                    Gravite::Attention,
                    format!("{nom} chaud ({chaud} °C)"),
                    format!("{faits}. {limite}"),
                )
                .conseil("Installer le dissipateur M.2 fourni avec la carte mère, ou améliorer le flux d'air du boîtier.")
            }
            _ => Constat::nouveau(
                "ssd.health",
                Gravite::Conforme,
                format!("{nom} en bonne santé"),
                format!("{faits}."),
            ),
        };
        constats.push(constat);
    }
}

/// Moins de 20 Go libres, ou moins de 10 % et moins de 50 Go.
fn presque_plein(libre_go: f64, part_libre: f64) -> bool {
    libre_go < 20.0 || (part_libre < 0.10 && libre_go < 50.0)
}

pub(super) fn stockage(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let mut vus: Vec<(&str, char)> = Vec::new();
    for jeux in &profil.jeux {
        let Some(lettre) = jeux.chemin.chars().next().map(|c| c.to_ascii_uppercase()) else {
            continue;
        };
        let sur_disque_dur = profil
            .disques
            .iter()
            .any(|d| d.lettres.contains(&lettre) && d.support == Support::DisqueDur);
        // Un seul signalement par lanceur et par lecteur.
        if !sur_disque_dur || vus.contains(&(&jeux.lanceur, lettre)) {
            continue;
        }
        vus.push((&jeux.lanceur, lettre));
        constats.push(
            Constat::nouveau(
                "storage.games",
                Gravite::Attention,
                format!("Jeux {} sur disque dur ({lettre}:)", jeux.lanceur),
                format!("Bibliothèque : {}. Les chargements et l'apparition des textures sont nettement plus lents que sur SSD.", jeux.chemin),
            )
            .conseil("Déplacer les jeux les plus joués vers un SSD (les lanceurs proposent une fonction « Déplacer »)."),
        );
    }
    let Some(espace) = profil.espace_systeme.filter(|e| e.total > 0) else {
        return;
    };
    // Go au sens de l'Explorateur, pour afficher le même chiffre que lui.
    let libre = espace.libre as f64 / f64::from(1_u32 << 30);
    constats.push(
        if presque_plein(libre, espace.libre as f64 / espace.total as f64) {
            Constat::nouveau(
                "storage.free",
                Gravite::Attention,
                format!("Disque système presque plein ({libre:.0} Go libres)"),
                "Windows et le pilote graphique ont besoin d'espace (cache des shaders, mises à jour).",
            )
            .conseil("Libérer de l'espace : Paramètres → Système → Stockage → Recommandations de nettoyage.")
        } else {
            Constat::nouveau(
                "storage.free",
                Gravite::Conforme,
                format!("Disque système : {libre:.0} Go libres"),
                "",
            )
        },
    );
}

fn reseau(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let mut filaire = false;
    for e in profil.reseau.iter().filter(|a| a.genre == GenreReseau::Ethernet) {
        filaire = true;
        let vitesse = debit(e.bits_par_seconde);
        if e.bits_par_seconde > 0 && e.bits_par_seconde < 1_000_000_000 {
            constats.push(
                Constat::nouveau(
                    "network.ethernet",
                    Gravite::Attention,
                    format!("Ethernet bridé à {vitesse}"),
                    format!("{}. Un lien en dessous de 1 Gb/s vient presque toujours d'un câble abîmé ou trop ancien (catégorie 5), d'une prise mal enfoncée, ou d'un équipement limité à 100 Mb/s : switch, port de box, ou adaptateur CPL (courant porteur), dont beaucoup n'ont que des ports à 100 Mb/s.", e.description),
                )
                .conseil("Essayer un autre câble (catégorie 5e, 6 ou plus) et un autre port de la box ou du switch. Avec un adaptateur CPL, vérifier sa fiche : s'il est limité à 100 Mb/s, seul un modèle à port gigabit lèvera la limite."),
            );
        } else if e.bits_par_seconde > 0 {
            constats.push(Constat::nouveau(
                "network.ethernet",
                Gravite::Conforme,
                format!("Ethernet à {vitesse}"),
                e.description.clone(),
            ));
        }
    }
    let wifi = profil.reseau.iter().find(|a| a.genre == GenreReseau::Wifi);
    if let Some(wifi) = wifi.filter(|_| !filaire) {
        let details: Vec<String> = [
            wifi.norme_wifi.clone(),
            wifi.signal_wifi.map(|s| format!("signal {s} %")),
            (wifi.bits_par_seconde > 0).then(|| format!("liaison {}", debit(wifi.bits_par_seconde))),
        ]
        .into_iter()
        .flatten()
        .collect();
        let detail = format!("{} · {}.", wifi.description, details.join(" · "));
        let constat =
            |gravite, titre: String| Constat::nouveau("network.wifi", gravite, titre, detail.clone());
        constats.push(match wifi.signal_wifi {
            Some(signal) if signal < 50 => constat(Gravite::Attention, format!("Signal Wi-Fi faible ({signal} %)"))
                .conseil(if profil.portable() {
                    "Se rapprocher de la box, ou utiliser la bande 5 GHz / 6 GHz."
                } else {
                    "Pour un PC fixe, l'Ethernet (ou le CPL) reste le plus stable. Sinon, rapprocher la box ou ajouter un répéteur."
                }),
            _ if !profil.portable() => constat(Gravite::Info, "PC fixe connecté en Wi-Fi".to_owned())
                .conseil("Pour le jeu en ligne, un câble Ethernet donne une latence plus basse et plus régulière."),
            Some(signal) => constat(Gravite::Conforme, format!("Wi-Fi correct (signal {signal} %)")),
            None => constat(Gravite::Conforme, "Connexion Wi-Fi active".to_owned()),
        });
    }
    if profil.reseau.is_empty() {
        constats.push(Constat::nouveau(
            "network.none",
            Gravite::Info,
            "Aucune connexion réseau détectée",
            "Aucune carte Ethernet ou Wi-Fi n'est connectée.",
        ));
    }
}

fn etat_de_windows(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let etat = &profil.etat;
    let disque = if etat.disque_systeme.is_empty() {
        "C:"
    } else {
        &etat.disque_systeme
    };
    match etat.protection_systeme {
        Some(false) => constats.push(
            Constat::nouveau(
                "system.protection",
                Gravite::Attention,
                format!("Protection du système désactivée sur {disque}"),
                "Sans elle, Windows ne peut pas créer de points de restauration : ni avant les modifications d'Aria, ni avant l'installation d'un pilote ou d'une mise à jour. (La sauvegarde propre à Aria reste disponible.)",
            )
            .conseil(format!("Rechercher « Créer un point de restauration » dans le menu Démarrer, sélectionner le disque {disque} (Système), Configurer → Activer la protection du système, avec environ 5 % d'espace disque.")),
        ),
        Some(true) => constats.push(Constat::nouveau(
            "system.protection",
            Gravite::Conforme,
            format!("Points de restauration actifs ({disque})"),
            "",
        )),
        None => {}
    }
    match etat.redemarrage_attendu {
        Some(true) => constats.push(
            Constat::nouveau(
                "system.reboot",
                Gravite::Info,
                "Redémarrage en attente",
                "Windows attend un redémarrage pour terminer l'installation de mises à jour.",
            )
            .conseil("Redémarrer le PC quand c'est possible."),
        ),
        Some(false) => constats.push(Constat::nouveau(
            "system.reboot",
            Gravite::Conforme,
            "Aucun redémarrage en attente",
            "",
        )),
        None => {}
    }
    let batterie = profil.batterie.as_ref().filter(|_| profil.portable());
    if let Some((batterie, sante)) = batterie.and_then(|b| b.sante().map(|s| (b, s))) {
        let wh = |mwh: u64| format!("{:.1}", mwh as f64 / 1000.0).replace('.', ",");
        let detail = format!(
            "Capacité actuelle : {} Wh sur {} Wh d'origine.",
            wh(batterie.capacite_pleine),
            wh(batterie.capacite_origine)
        );
        let constat =
            |gravite, titre: String| Constat::nouveau("battery.health", gravite, titre, detail.clone());
        constats.push(if sante < 60 {
            constat(Gravite::Attention, format!("Batterie usée ({sante} % de sa capacité d'origine)"))
                .conseil("Une batterie sous 60 % se remplace généralement : voir le service après-vente du fabricant.")
        } else if sante < 80 {
            constat(Gravite::Info, format!("Batterie à {sante} % de sa capacité d'origine"))
                .conseil("Usure normale avec le temps. Limiter la charge à 80 % (option souvent proposée par le fabricant) la ralentit.")
        } else {
            constat(Gravite::Conforme, format!("Batterie à {sante} % de sa capacité d'origine"))
        });
    }
}

pub(super) fn reseau_et_etat(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    reseau(contexte, constats);
    etat_de_windows(contexte, constats);
}

pub(super) fn limite_de_charge(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    if !profil.portable() || !profil.machine.batterie {
        return;
    }
    let constat = |gravite, titre: &str, detail: String| {
        Constat::nouveau("battery.chargelimit", gravite, titre, detail)
    };
    let Some(limite) = &profil.limite_de_charge else {
        if let Some(fabricant) = profil.limite_a_lire {
            constats.push(
                constat(
                    Gravite::Info,
                    "Limite de charge de la batterie : à lire avec les droits",
                    format!(
                        "{POURQUOI} Chez {}, elle ne se lit qu'avec les droits administrateur.",
                        fabricant.nom()
                    ),
                )
                .conseil("Optimisation → Batterie : « Lire la limite de charge »."),
            );
            return;
        }
        constats.push(
            constat(
                Gravite::Info,
                "Limite de charge de la batterie : à régler chez le fabricant",
                format!("{POURQUOI} Ce portable n'expose pas sa limite de charge à Aria Cockpit."),
            )
            .conseil(conseil(&profil.machine.fabricant, &profil.machine.modele)),
        );
        return;
    };
    let fabricant = limite.fabricant.nom();
    if limite.protege {
        constats.push(constat(
            Gravite::Conforme,
            "Limite de charge de la batterie active",
            format!("{} ({fabricant}).", limite.affiche),
        ));
        return;
    }
    let mut mode = limite.affiche.chars();
    let mode: String = mode
        .next()
        .map(char::to_lowercase)
        .into_iter()
        .flatten()
        .chain(mode)
        .collect();
    constats.push(
        constat(
            Gravite::Info,
            "Batterie chargée jusqu'à 100 %",
            format!("Mode de charge : {mode} ({fabricant}). {POURQUOI}"),
        )
        .conseil(
            limite
                .blocage
                .clone()
                .unwrap_or_else(|| "Optimisation → Batterie : limite de charge.".to_owned()),
        ),
    );
}

/// À partir de ce nombre de programmes désactivables, ils valent la peine d'être revus.
const A_REVOIR: usize = 5;

pub(super) fn demarrage(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let actifs = contexte.profil.demarrage.iter().filter(|p| p.actif);
    let noms = |gardes: bool| {
        let mut noms: Vec<&str> = actifs
            .clone()
            .filter(|p| p.garde() == gardes)
            .map(|p| p.affiche.as_str())
            .collect();
        noms.sort_by_key(|n| n.to_lowercase());
        noms.dedup_by_key(|n| n.to_lowercase());
        noms
    };
    let (libres, gardes) = (noms(false), noms(true));
    let total = libres.len() + gardes.len();
    if total == 0 {
        return;
    }
    let programmes = if total == 1 {
        "1 programme".to_owned()
    } else {
        format!("{total} programmes")
    };
    let titre = match libres.len() {
        0 => format!("{programmes} au démarrage, tous gardés"),
        1 => format!("{programmes} au démarrage, dont 1 désactivable"),
        n => format!("{programmes} au démarrage, dont {n} désactivables"),
    };
    let detail = [
        (!libres.is_empty()).then(|| format!("Désactivables : {}.", libres.join(", "))),
        (!gardes.is_empty())
            .then(|| format!("Gardés (sécurité de Windows, pilotes) : {}.", gardes.join(", "))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let revoir = libres.len() >= A_REVOIR;
    let gravite = if revoir { Gravite::Info } else { Gravite::Conforme };
    let constat = Constat::nouveau("startup", gravite, titre, detail);
    constats.push(if revoir {
        constat.conseil(format!(
            "Optimisation → Démarrage : {} programmes à revoir, désactivation réversible.",
            libres.len()
        ))
    } else {
        constat
    });
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::super::essais::jouer;
    use super::*;
    use crate::profil::{BibliothequeDeJeux, Correctifs, EspaceDisque, Processeur, Profil, ProfilPareFeu};

    #[test]
    fn seuls_les_processeurs_touches_sont_juges() {
        for (nom, touche) in [
            ("13th Gen Intel(R) Core(TM) i9-13900K", true),
            ("Intel(R) Core(TM) i5-14400F", true),
            ("13th Gen Intel(R) Core(TM) i7-13700HX", false),
            ("Intel(R) Core(TM) i7-13700T", false),
            ("12th Gen Intel(R) Core(TM) i7-12700K", false),
        ] {
            assert_eq!(processeur_touche(nom), touche, "{nom}");
        }
    }

    #[test]
    fn le_microcode_se_juge_sur_les_seules_puces_raptor_lake() {
        let mut profil = Profil {
            processeur: Processeur {
                nom: "Intel(R) Core(TM) i7-14700K".to_owned(),
                modele_cpuid: Some(183),
                microcode: Some(0x129),
                ..Processeur::default()
            },
            ..Profil::default()
        };
        assert_eq!(jouer(microcode, &profil)[0].gravite, Gravite::Critique);
        profil.processeur.microcode = Some(0x12B);
        assert_eq!(jouer(microcode, &profil)[0].gravite, Gravite::Info);
        profil.processeur.microcode = Some(0x12F);
        assert_eq!(jouer(microcode, &profil)[0].gravite, Gravite::Conforme);
        profil.processeur.modele_cpuid = Some(191);
        assert!(jouer(microcode, &profil).is_empty());
        profil.processeur.modele_cpuid = None;
        assert_eq!(jouer(microcode, &profil).len(), 1);
    }

    fn pare_feu_de(public: bool, tiers: Option<&str>) -> Profil {
        let mut profil = Profil::default();
        profil.protections.pare_feu = [("Domaine", true), ("Privé", true), ("Public", public)]
            .map(|(nom, actif)| ProfilPareFeu {
                nom: nom.to_owned(),
                actif,
            })
            .to_vec();
        profil.protections.pare_feu_tiers = tiers.map(str::to_owned);
        profil
    }

    #[test]
    fn un_pare_feu_coupe_alerte_sauf_si_un_autre_protege() {
        assert_eq!(
            jouer(pare_feu, &pare_feu_de(true, None))[0].gravite,
            Gravite::Conforme
        );
        let seul = &jouer(pare_feu, &pare_feu_de(false, None))[0];
        assert_eq!(seul.gravite, Gravite::Attention);
        assert!(seul.titre.contains("public"));
        let tiers = pare_feu_de(false, Some("Bitdefender Firewall"));
        assert_eq!(jouer(pare_feu, &tiers)[0].gravite, Gravite::Info);
        assert!(jouer(pare_feu, &Profil::default()).is_empty());
    }

    #[test]
    fn des_correctifs_de_plus_de_45_jours_sont_en_retard() {
        let mut profil = Profil::default();
        assert!(jouer(correctifs, &profil).is_empty());
        profil.protections.correctifs = Some(Correctifs { dernier: None });
        assert_eq!(jouer(correctifs, &profil)[0].gravite, Gravite::Info);
        // Aujourd'hui, dans ces essais : le 3 novembre 2026.
        for (mois, jour, gravite) in [
            (Month::October, 29, Gravite::Conforme),
            (Month::September, 19, Gravite::Conforme),
            (Month::September, 18, Gravite::Attention),
        ] {
            profil.protections.correctifs = Some(Correctifs {
                dernier: Date::from_calendar_date(2026, mois, jour).ok(),
            });
            assert_eq!(jouer(correctifs, &profil)[0].gravite, gravite, "{mois} {jour}");
        }
    }

    #[test]
    fn un_ssd_se_juge_sur_son_usure_puis_sa_temperature() {
        let mut profil = Profil {
            disques: vec![Disque {
                modele: "CT1000".to_owned(),
                support: Support::Ssd,
                lettres: vec!['C'],
                temperature: Some(74),
                usure_pourcent: Some(3),
                ..Disque::default()
            }],
            ..Profil::default()
        };
        assert_eq!(jouer(ssd, &profil)[0].gravite, Gravite::Conforme);
        profil.disques[0].temperature = Some(75);
        assert_eq!(jouer(ssd, &profil)[0].id, "ssd.temperature");
        // Le maximum annoncé par le disque l'emporte.
        profil.disques[0].temperature_max = Some(85);
        assert_eq!(jouer(ssd, &profil)[0].id, "ssd.health");
        profil.disques[0].usure_pourcent = Some(95);
        assert_eq!(jouer(ssd, &profil)[0].gravite, Gravite::Critique);
    }

    #[test]
    fn le_disque_systeme_presque_plein_et_les_jeux_sur_disque_dur() {
        for (libre, part, plein) in [
            (15.0, 0.30, true),
            (40.0, 0.08, true),
            (177.0, 0.095, false),
            (492.0, 0.53, false),
        ] {
            assert_eq!(presque_plein(libre, part), plein, "{libre} {part}");
        }
        let jeux = |chemin: &str| BibliothequeDeJeux {
            lanceur: "Steam".to_owned(),
            chemin: chemin.to_owned(),
        };
        let profil = Profil {
            disques: vec![Disque {
                support: Support::DisqueDur,
                lettres: vec!['D'],
                ..Disque::default()
            }],
            jeux: vec![jeux(r"d:\Steam"), jeux(r"D:\Autre"), jeux(r"C:\Steam")],
            espace_systeme: Some(EspaceDisque {
                libre: 10 << 30,
                total: 100 << 30,
            }),
            ..Profil::default()
        };
        let constats = jouer(stockage, &profil);
        assert_eq!(constats.len(), 2);
        assert!(constats[0].titre.contains("(D:)"));
        assert!(constats[1].titre.contains("10 Go libres"));
    }

    #[test]
    fn les_programmes_au_demarrage_se_comptent_a_part_des_gardes() {
        use crate::demarrage::Programme;
        let programme = |nom: &str, commande: &str, actif| Programme {
            nom: nom.to_owned(),
            affiche: nom.to_owned(),
            commande: commande.to_owned(),
            actif,
            ..Programme::default()
        };
        let pilote = r"C:\windows\System32\DriverStore\FileRepository\x.inf_1\x.exe";
        let libre = r"C:\Program Files\x\x.exe";
        let mut profil = Profil {
            demarrage: vec![
                programme("Realtek", pilote, true),
                programme("Spotify", libre, true),
                programme("Opera GX", libre, true),
                programme("Zoom", libre, false),
            ],
            ..Profil::default()
        };
        let constat = &jouer(demarrage, &profil)[0];
        assert_eq!(constat.titre, "3 programmes au démarrage, dont 2 désactivables");
        assert_eq!(
            constat.detail,
            "Désactivables : Opera GX, Spotify. Gardés (sécurité de Windows, pilotes) : Realtek."
        );
        assert_eq!((constat.gravite, &constat.conseil), (Gravite::Conforme, &None));
        profil.demarrage = (1..=5)
            .map(|i| programme(&format!("Outil {i}"), libre, true))
            .collect();
        assert_eq!(jouer(demarrage, &profil)[0].gravite, Gravite::Info);
        profil.demarrage = vec![programme("Zoom", libre, false)];
        assert!(jouer(demarrage, &profil).is_empty());
    }
}
