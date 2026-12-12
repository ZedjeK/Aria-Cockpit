//! La carte graphique et les écrans : branchement, lien PCIe, Resizable BAR, DLSS, pilote.

use super::{Constat, Contexte, Gravite, date_fr, jours};
use crate::catalogue;
use crate::pilote::relie_a_nvidia;
use crate::profil::{Connexion, Demarrage, Ecran, Profil};

/// Le nombre de modèle qui suit « RTX », « GTX » ou « GT » : « RTX A4000 » → 4000.
fn numero(nom: &str, gamme: &str) -> Option<u32> {
    let mut mots = nom.split_whitespace().map(str::to_ascii_uppercase);
    mots.find(|m| m == gamme || m.starts_with(gamme)).and_then(|mot| {
        let colle = mot.get(gamme.len()..).unwrap_or_default().to_owned();
        let suite = std::iter::once(colle).chain(mots.by_ref().take(2));
        suite.into_iter().find_map(|m| {
            let chiffres: String = m
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            chiffres.parse().ok()
        })
    })
}

/// L'écran est-il relié à la puce graphique du processeur ?
fn sur_la_puce_integree(ecran: &Ecran, profil: &Profil) -> bool {
    profil
        .cartes
        .iter()
        .any(|c| c.integree() && c.nom.trim().eq_ignore_ascii_case(ecran.carte.trim()))
}

pub(super) fn branchement_des_ecrans(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    // Sur un portable, passer par la puce intégrée est normal (Optimus).
    if profil.portable() || profil.carte_nvidia().is_none() {
        return;
    }
    for ecran in profil.ecrans.iter().filter(|e| sur_la_puce_integree(e, profil)) {
        let (gravite, suite) = if ecran.principal {
            (Gravite::Critique, "")
        } else {
            (Gravite::Info, " Acceptable pour un écran secondaire hors jeu.")
        };
        constats.push(
            Constat::nouveau(
                "display.connection",
                gravite,
                format!("{} branché sur la carte mère", ecran.nom),
                format!(
                    "Cet écran est relié à « {} » : la carte NVIDIA ne calcule pas son image.{suite}",
                    ecran.carte
                ),
            )
            .conseil("Brancher le câble sur une sortie de la carte graphique (à l'arrière, plus bas que les sorties de la carte mère)."),
        );
    }
}

pub(super) fn connexion_des_ecrans(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    for e in &contexte.profil.ecrans {
        // Rien à dire sur la connexion de l'écran intégré d'un portable.
        if let Some(connexion) = e.connexion.nom().filter(|_| e.connexion != Connexion::Interne) {
            let haute = u64::from(e.largeur) * u64::from(e.hauteur) >= 2560 * 1440;
            let constat = if e.connexion == Connexion::Hdmi && haute && e.frequence_max <= 60 {
                Constat::nouveau(
                    "display.link",
                    Gravite::Info,
                    format!("{} en HDMI à {} Hz", e.nom, e.frequence_max),
                    format!(
                        "En {}x{}, la connexion HDMI n'offre pas plus de {} Hz. Normal pour un écran ou un téléviseur {} Hz ; s'il est vendu pour une fréquence plus élevée, c'est le câble ou la version HDMI qui la bride.",
                        e.largeur, e.hauteur, e.frequence_max, e.frequence_max
                    ),
                )
                .conseil("Utiliser un câble DisplayPort, ou un câble HDMI 2.1 certifié « Ultra High Speed ».")
            } else if matches!(e.connexion, Connexion::Vga | Connexion::Dvi) {
                Constat::nouveau(
                    "display.link",
                    Gravite::Info,
                    format!("{} : connexion {connexion} ancienne", e.nom),
                    format!("Le {connexion} limite la résolution et la fréquence, et ne gère ni le HDR ni G-Sync / FreeSync."),
                )
                .conseil("Passer en DisplayPort ou HDMI si l'écran le permet.")
            } else {
                Constat::nouveau(
                    "display.link",
                    Gravite::Conforme,
                    format!("{} en {connexion}", e.nom),
                    format!("{}x{} à {} Hz.", e.largeur, e.hauteur, e.frequence),
                )
            };
            constats.push(constat);
        }
        if e.hdr_possible == Some(true) && e.hdr_actif == Some(false) {
            constats.push(
                Constat::nouveau(
                    "display.hdr",
                    Gravite::Info,
                    format!("{} : HDR disponible mais désactivé", e.nom),
                    "L'écran accepte le HDR. Activé, il rend les jeux et films compatibles plus lumineux et contrastés ; sur le bureau, les couleurs peuvent paraître un peu ternes selon l'écran.",
                )
                .conseil("Paramètres → Système → Écran → Utiliser le HDR. L'application « Étalonnage HDR de Windows » (gratuite, Microsoft Store) aide à le régler. Le HDR automatique peut ensuite l'appliquer aux jeux plus anciens."),
            );
        } else if e.hdr_actif == Some(true) {
            constats.push(Constat::nouveau(
                "display.hdr",
                Gravite::Conforme,
                format!("{} : HDR actif", e.nom),
                "",
            ));
        }
    }
}

/// Les lignes PCIe qu'une carte utilise : certaines n'en ont que 4 ou 8.
fn largeur_native(nom: &str) -> u32 {
    match (numero(nom, "RTX"), numero(nom, "GTX"), numero(nom, "GT")) {
        (_, _, Some(1030)) => 4,
        (Some(3050 | 4060 | 5050 | 5060), _, _) | (_, Some(1630), _) => 8,
        _ => 16,
    }
}

pub(super) fn lien_pcie(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let (Some(lien), Some(carte)) = (&profil.lien_nvidia, profil.carte_nvidia()) else {
        return;
    };
    if lien.largeur_max == 0 {
        return;
    }
    let resume = format!("PCIe Gen{} x{}", lien.gen_max, lien.largeur_max);
    if profil.portable() {
        constats.push(Constat::nouveau(
            "pcie.link",
            Gravite::Conforme,
            resume,
            "PC portable : lien fixé par le fabricant.",
        ));
        return;
    }
    let native = largeur_native(&carte.nom);
    let avant = constats.len();
    if lien.largeur_max < native {
        constats.push(
            Constat::nouveau(
                "pcie.width",
                Gravite::Attention,
                format!("Carte graphique en x{} au lieu de x{native}", lien.largeur_max),
                "La carte ne dispose pas de toutes ses lignes PCIe.",
            )
            .conseil("Vérifier que la carte est dans le premier port PCIe (le plus proche du processeur) et bien enfoncée. Sur certaines cartes mères, un SSD NVMe dans certains emplacements partage les lignes de ce port : voir le manuel."),
        );
    }
    if lien.gen_carte > 0 && lien.gen_max < lien.gen_carte {
        let grave = native <= 8 && lien.gen_max <= 3;
        let detail = if grave {
            format!(
                "Cette carte n'utilise que {native} lignes : en Gen{}, sa bande passante est nettement réduite.",
                lien.gen_max
            )
        } else if native < 16 {
            format!(
                "Cette carte n'utilise que {native} lignes, mais en Gen{} la perte reste faible (environ 1 à 2 % en jeu).",
                lien.gen_max
            )
        } else {
            "Impact généralement faible en x16.".to_owned()
        };
        constats.push(
            Constat::nouveau(
                "pcie.gen",
                if grave { Gravite::Attention } else { Gravite::Info },
                format!("Lien PCIe Gen{} alors que la carte supporte Gen{}", lien.gen_max, lien.gen_carte),
                detail,
            )
            .conseil("Causes possibles : carte mère ou processeur plus anciens (normal), câble « riser » (boîtiers à carte verticale), ou génération du port forcée dans le BIOS."),
        );
    }
    if constats.len() == avant {
        constats.push(Constat::nouveau(
            "pcie.link",
            Gravite::Conforme,
            resume,
            "Lien PCIe complet.",
        ));
    }
}

/// La plateforme prend-elle le Resizable BAR en charge (Intel 10e génération, AMD Ryzen 5000) ? `None` : cela dépend
/// de la carte mère, ou le nom n'est pas reconnu.
fn plateforme_resizable_bar(processeur: &str) -> Option<bool> {
    let nom = processeur
        .replace("(R)", "")
        .replace("(TM)", "")
        .to_ascii_uppercase();
    let mots: Vec<&str> = nom.split_whitespace().collect();
    let chiffres = |mot: &str| mot.chars().take_while(char::is_ascii_digit).count();
    if nom.contains("CORE ULTRA")
        || mots
            .windows(3)
            .any(|m| matches!(m, ["CORE", "3" | "5" | "7" | "9", n] if chiffres(n) == 3))
    {
        return Some(true);
    }
    // « i7-10700 » : 5 chiffres depuis la 10e génération, 4 avant.
    let intel = mots.iter().find_map(|mot| {
        let (serie, modele) = mot.split_once('-')?;
        matches!(serie, "I3" | "I5" | "I7" | "I9")
            .then(|| chiffres(modele))
            .filter(|n| (4..=5).contains(n))
    });
    if let Some(longueur) = intel {
        return Some(longueur == 5);
    }
    // « Ryzen 7 5800X3D » : le premier chiffre du modèle est la génération.
    let depart = mots.iter().position(|m| *m == "RYZEN")?;
    let modele = mots
        .iter()
        .skip(depart + 2)
        .find(|m| **m != "PRO")
        .filter(|m| chiffres(m) == 4)?;
    match modele.chars().next()? {
        '5'..='9' => Some(true),
        '3' | '4' => None,
        _ => Some(false),
    }
}

pub(super) fn resizable_bar(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    const GAIN: &str =
        "Gain variable selon les jeux : le pilote NVIDIA ne l'utilise que pour une liste de jeux validés.";
    let profil = contexte.profil;
    let (Some(lien), Some(carte)) = (&profil.lien_nvidia, profil.carte_nvidia()) else {
        return;
    };
    if lien.bar1_mio == 0 {
        return;
    }
    let constat = |gravite, titre: &str, detail: String| Constat::nouveau("rebar", gravite, titre, detail);
    if lien.bar1_mio > 256 {
        constats.push(constat(
            Gravite::Conforme,
            "Resizable BAR actif",
            format!("Fenêtre mémoire : {} Mio.", lien.bar1_mio),
        ));
        return;
    }
    let rtx = numero(&carte.nom, "RTX");
    // RTX 20 et plus anciennes : non pris en charge.
    let Some(rtx) = rtx.filter(|n| (3000..6000).contains(n)) else {
        return;
    };
    if profil.portable() {
        constats.push(
            constat(
                Gravite::Info,
                "Resizable BAR inactif",
                format!("Sur portable, il dépend du fabricant. {GAIN}"),
            )
            .conseil("Vérifier si une mise à jour du BIOS du portable l'ajoute (page support du fabricant)."),
        );
        return;
    }
    if profil.micrologiciel.demarrage == Demarrage::Ancien {
        constats.push(
            constat(
                Gravite::Attention,
                "Resizable BAR impossible : Windows démarre en ancien mode (Legacy)",
                format!("Le Resizable BAR exige le mode UEFI. {GAIN}"),
            )
            .conseil("NE PAS désactiver le CSM dans cet état : Windows ne démarrerait plus. Il faut d'abord convertir le disque système en GPT (outil officiel Microsoft MBR2GPT, après sauvegarde) ou réinstaller Windows en mode UEFI."),
        );
        return;
    }
    // Les premières RTX 3060 Ti à 3090 demandent aussi une mise à jour du firmware de la carte.
    let ti = carte.nom.to_ascii_uppercase().contains("3060 TI");
    let vbios = if ti || matches!(rtx, 3070 | 3080 | 3090) {
        " Les premières RTX 3060 Ti, 3070, 3080 et 3090 demandent aussi une mise à jour du firmware de la carte (VBIOS), sur le site de son fabricant."
    } else {
        ""
    };
    let processeur = &profil.processeur.nom;
    let plateforme = plateforme_resizable_bar(processeur);
    if plateforme != Some(true) {
        let debut = if plateforme == Some(false) {
            format!(
                "Ton processeur ({processeur}) est antérieur aux plateformes prises en charge (Intel 10e génération, AMD Ryzen 5000) : la carte mère ne le propose généralement pas. "
            )
        } else {
            "La prise en charge dépend de la carte mère et de son BIOS (Intel 10e génération et plus, AMD Ryzen 5000 et plus). ".to_owned()
        };
        constats.push(
            constat(Gravite::Info, "Resizable BAR inactif", format!("{debut}{GAIN}{vbios}"))
                .conseil("Chercher « Re-Size BAR » ou « Smart Access Memory » dans le BIOS après l'avoir mis à jour ; si l'option n'existe pas, la plateforme ne le permet pas."),
        );
        return;
    }
    let mut etapes = vec!["Dans cet ordre :".to_owned()];
    for (rang, option) in ["csm", "above_4g", "rebar"].into_iter().enumerate() {
        etapes.extend(
            contexte
                .bios
                .etapes(option)
                .into_iter()
                .enumerate()
                .map(|(i, etape)| {
                    if i == 0 {
                        format!("{}. {etape}", rang + 1)
                    } else {
                        format!("   {etape}")
                    }
                }),
        );
    }
    constats.push(
        constat(
            Gravite::Attention,
            "Resizable BAR inactif",
            format!("Windows démarre bien en UEFI : l'activation est sans risque. {GAIN}"),
        )
        .conseil(format!("Activer les trois options BIOS ci-dessous. Si l'option Re-Size BAR n'apparaît pas, activer d'abord Above 4G Decoding, ou mettre à jour le BIOS.{vbios}"))
        .etapes(etapes)
        .dans_le_bios(),
    );
}

pub(super) fn dlss(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let Some(carte) = contexte.profil.carte_nvidia() else {
        return;
    };
    let nom = &carte.nom;
    // La table des modèles dit ce que le nom seul tait (GTX 16 : Turing sans DLSS, RTX 2050 : Ampere).
    let modele = catalogue::trouver(nom);
    if let Some(modele) = modele.as_ref().filter(|m| !m.rtx) {
        constats.push(
            Constat::nouveau(
                "nvidia.dlss",
                Gravite::Info,
                "DLSS indisponible sur cette carte",
                format!("La {nom} ({}) n'a pas les cœurs Tensor du DLSS.", modele.architecture()),
            )
            .conseil("Dans les jeux, préfère FSR ou XeSS : ces techniques de mise à l'échelle fonctionnent sur toutes les cartes."),
        );
        return;
    }
    let generation_images = match modele.as_ref().map(|m| m.arch.as_str()) {
        Some("Blackwell") => {
            " Elle gère aussi la génération multi-images (plusieurs images générées pour une calculée)."
        }
        Some("Ada") => " Elle gère aussi la génération d'images (Frame Generation).",
        _ => "",
    };
    match numero(nom, "RTX").map(|n| n / 1000) {
        Some(4 | 5) => constats.push(
            Constat::nouveau(
                "nvidia.dlss",
                Gravite::Conforme,
                "DLSS : carte compatible avec les modèles les plus récents",
                format!("La {nom} accélère le FP8 : le modèle DLSS le plus récent améliore l'image pour un faible coût.{generation_images}"),
            )
            .conseil("À régler jeu par jeu dans l'application NVIDIA, plutôt qu'en global.")
            .etapes([
                "Application NVIDIA → Graphismes → Paramètres du programme → choisir le jeu".to_owned(),
                "Remplacement DLSS – Paramètres prédéfinis du modèle → le préréglage le plus récent".to_owned(),
                "« Mouvement fluide » génère des images pour les jeux sans DLSS Frame Generation, avec un peu plus de latence : à activer aussi jeu par jeu, plutôt pour les jeux solo".to_owned(),
            ]),
        ),
        Some(2 | 3) => constats.push(
            Constat::nouveau(
                "nvidia.dlss",
                Gravite::Conforme,
                "DLSS : garder le préréglage K",
                format!("La {nom} n'accélère pas le FP8 : les modèles DLSS 4.5 les plus récents peuvent y coûter des images par seconde."),
            )
            .conseil("Si tu remplaces le modèle DLSS d'un jeu, préfère le préréglage K.")
            .etapes([
                "Application NVIDIA → Graphismes → Paramètres du programme → choisir le jeu".to_owned(),
                "Remplacement DLSS – Paramètres prédéfinis du modèle → Preset K (ou laisser le choix du jeu)".to_owned(),
            ]),
        ),
        _ => {}
    }
}

pub(super) fn pilote(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let Some((carte, date)) = contexte
        .profil
        .carte_nvidia()
        .and_then(|c| c.date_pilote.map(|d| (c, d)))
    else {
        return;
    };
    let mois = jours(date, contexte.aujourd_hui) as f64 / 30.4;
    let version = carte.pilote_constructeur.as_deref().unwrap_or(&carte.pilote);
    let le = date_fr(date);
    let conseil = "Mettre à jour via l'application NVIDIA ou le site nvidia.com.";
    constats.push(if mois > 12.0 {
        Constat::nouveau(
            "gpu.driver",
            Gravite::Attention,
            format!("Pilote NVIDIA ancien ({version})"),
            format!("Daté du {le}. Les pilotes récents corrigent des bugs et optimisent les nouveaux jeux."),
        )
        .conseil(conseil)
    } else if mois > 6.0 {
        Constat::nouveau(
            "gpu.driver",
            Gravite::Info,
            format!("Pilote NVIDIA de plus de 6 mois ({version})"),
            format!("Daté du {le}."),
        )
        .conseil(conseil)
    } else {
        Constat::nouveau(
            "gpu.driver",
            Gravite::Conforme,
            format!("Pilote NVIDIA récent ({version})"),
            format!("Daté du {le}."),
        )
    });
}

/// Sans le pilote, les réglages NVIDIA ne sont pas proposés.
pub(super) fn acces_au_pilote(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let Some(pilote) = &contexte.profil.pilote_nvidia else {
        return;
    };
    if let Some(erreur) = &pilote.erreur {
        constats.push(
            Constat::nouveau(
                "nvidia.nvapi",
                Gravite::Info,
                "Réglages NVIDIA indisponibles",
                format!(
                    "Le pilote NVIDIA ne répond pas ({erreur}) : les réglages NVIDIA ne sont pas proposés."
                ),
            )
            .conseil("Installe ou réinstalle le pilote NVIDIA, puis relance l'analyse."),
        );
    } else if let Some(erreur) = &pilote.erreur_reglages {
        constats.push(
            Constat::nouveau(
                "nvidia.nvapi",
                Gravite::Info,
                "Réglages du pilote NVIDIA illisibles",
                format!(
                    "Lecture du profil global impossible ({erreur}) : seule la plage dynamique des écrans est proposée."
                ),
            )
            .conseil("Ferme le Panneau de configuration NVIDIA et l'application NVIDIA, puis relance l'analyse."),
        );
    }
}

/// G-SYNC possible mais éteint : le réglage « G-SYNC » le rallume ; s'il est déjà sur un mode actif, c'est
/// l'application NVIDIA qui le coupe.
pub(super) fn g_sync(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let Some(pilote) = &contexte.profil.pilote_nvidia else {
        return;
    };
    for ecran in contexte.profil.ecrans.iter().filter(|e| relie_a_nvidia(e)) {
        let Some(vrr) = pilote.ecran(&ecran.sortie).and_then(|e| e.vrr) else {
            continue;
        };
        if vrr.allume() {
            constats.push(Constat::nouveau(
                "nvidia.gsync",
                Gravite::Conforme,
                format!("G-SYNC actif : {}", ecran.nom),
                format!(
                    "Fréquence adaptative jusqu'à {} Hz : ni déchirure ni saccade quand les images par seconde varient.",
                    ecran.frequence_max
                ),
            ));
        } else if vrr.possible {
            let gravite = if ecran.principal {
                Gravite::Attention
            } else {
                Gravite::Info
            };
            constats.push(
                Constat::nouveau(
                    "nvidia.gsync",
                    gravite,
                    format!("G-SYNC disponible mais désactivé : {}", ecran.nom),
                    "L'écran et son branchement permettent G-SYNC (ou G-SYNC Compatible), mais il n'est pas activé.",
                )
                .conseil("L'activer, puis relancer l'analyse : Aria proposera la synchronisation et la limite adaptées.")
                .etapes(
                    [
                        "Optimisation → NVIDIA → réglage « G-SYNC » : le cocher, puis Appliquer",
                        "S'il est déjà sur un mode actif : Application NVIDIA → Système → Écrans → G-SYNC, activer",
                        "Ou Panneau de configuration NVIDIA → Affichage → Configurer G-SYNC → Activer G-SYNC, G-SYNC \
                         Compatible, puis « Activer pour le mode plein écran »",
                    ]
                    .map(str::to_owned),
                ),
            );
        }
    }
}

/// Une limite de puissance éloignée de l'usine, à 2 % près, mérite d'être sue : un autre outil a pu la poser.
pub(super) fn puissance_gpu(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let Some((posee, usine)) = contexte.profil.puissance_gpu.filter(|(_, usine)| *usine > 0) else {
        return;
    };
    let pour_cent = (u64::from(posee) * 100 + u64::from(usine) / 2) / u64::from(usine);
    if (98..=102).contains(&pour_cent) {
        return;
    }
    let detail = format!(
        "{} W au lieu de {} W ({pour_cent} %). Réglée par la page Réglage GPU, ou par un autre outil : application \
         NVIDIA, MSI Afterburner ou profil du fabricant de la carte.",
        posee / 1000,
        usine / 1000
    );
    constats.push(if posee < usine {
        Constat::nouveau("nvidia.power", Gravite::Info, "Limite de puissance de la carte réduite", detail).conseil(
            "Si ce n'est pas voulu : remets par défaut les « Limites de performance » de l'application NVIDIA, ou règle \
             la limite dans la page Réglage GPU.",
        )
    } else {
        Constat::nouveau("nvidia.power", Gravite::Info, "Limite de puissance de la carte relevée", detail).conseil(
            "Vérifie que ton alimentation a la puissance recommandée et que le câble de la carte est enfoncé à fond.",
        )
    });
}

#[cfg(test)]
mod tests {
    use super::super::essais::jouer;
    use super::*;
    use crate::pilote::{EcranNvidia, EtatVrr, PiloteNvidia};
    use crate::profil::{CarteGraphique, Constructeur, GenreMachine, LienNvidia, Processeur};

    fn tour() -> Profil {
        let carte = |nom: &str, constructeur| CarteGraphique {
            nom: nom.to_owned(),
            constructeur,
            ..CarteGraphique::default()
        };
        Profil {
            cartes: vec![
                carte("Intel(R) UHD Graphics 770", Constructeur::Intel),
                carte("NVIDIA GeForce RTX 4080 SUPER", Constructeur::Nvidia),
            ],
            lien_nvidia: Some(LienNvidia {
                gen_max: 4,
                gen_carte: 4,
                largeur_max: 16,
                bar1_mio: 16384,
                ..LienNvidia::default()
            }),
            processeur: Processeur {
                nom: "12th Gen Intel(R) Core(TM) i7-12700K".to_owned(),
                ..Processeur::default()
            },
            ..Profil::default()
        }
    }

    #[test]
    fn g_sync_coupe_est_a_corriger_sur_l_ecran_principal() {
        let mut profil = tour();
        profil.ecrans.push(Ecran {
            sortie: "D1".to_owned(),
            nom: "LG".to_owned(),
            carte: "NVIDIA GeForce RTX 4080 SUPER".to_owned(),
            principal: true,
            ..Ecran::default()
        });
        let etat = |demande| {
            Some(PiloteNvidia {
                ecrans: vec![EcranNvidia {
                    sortie: "D1".to_owned(),
                    vrr: Some(EtatVrr {
                        possible: true,
                        demande,
                        ..EtatVrr::default()
                    }),
                    couleurs: None,
                }],
                ..PiloteNvidia::default()
            })
        };
        profil.pilote_nvidia = etat(false);
        assert_eq!(jouer(g_sync, &profil)[0].gravite, Gravite::Attention);
        profil.pilote_nvidia = etat(true);
        assert_eq!(jouer(g_sync, &profil)[0].gravite, Gravite::Conforme);
        assert!(jouer(acces_au_pilote, &profil).is_empty());
        profil.pilote_nvidia = Some(PiloteNvidia {
            erreur: Some("absent".to_owned()),
            ..PiloteNvidia::default()
        });
        assert_eq!(jouer(acces_au_pilote, &profil)[0].id, "nvidia.nvapi");
    }

    #[test]
    fn une_limite_de_puissance_changee_est_signalee_a_deux_pour_cent_pres() {
        let mut profil = tour();
        for posee in [320_000, 316_000] {
            profil.puissance_gpu = Some((posee, 320_000));
            assert!(jouer(puissance_gpu, &profil).is_empty(), "{posee}");
        }
        profil.puissance_gpu = Some((272_000, 320_000));
        let constat = &jouer(puissance_gpu, &profil)[0];
        assert!(constat.detail.starts_with("272 W au lieu de 320 W (85 %)"));
        profil.puissance_gpu = Some((272_000, 0));
        assert!(jouer(puissance_gpu, &profil).is_empty());
    }

    #[test]
    fn un_ecran_sur_la_puce_integree_est_signale() {
        let mut profil = tour();
        profil.ecrans.push(Ecran {
            nom: "Écran".to_owned(),
            carte: "Intel(R) UHD Graphics 770".to_owned(),
            principal: true,
            ..Ecran::default()
        });
        assert_eq!(
            jouer(branchement_des_ecrans, &profil)[0].gravite,
            Gravite::Critique
        );
        // Un écran virtuel ou un dock ne sont pas la carte mère.
        for carte in [
            "NVIDIA GeForce RTX 4080 SUPER",
            "Microsoft Remote Display Adapter",
            "Parsec Virtual Display Adapter",
            "DisplayLink USB Device",
        ] {
            profil.ecrans[0].carte = carte.to_owned();
            assert!(jouer(branchement_des_ecrans, &profil).is_empty(), "{carte}");
        }
        profil.ecrans[0].carte = "Intel(R) UHD Graphics 770".to_owned();
        profil.machine.genre = GenreMachine::Portable;
        assert!(jouer(branchement_des_ecrans, &profil).is_empty());
    }

    #[test]
    fn les_lignes_natives_d_une_carte_sont_connues() {
        for (nom, lignes) in [
            ("NVIDIA GeForce GT 1030", 4),
            ("NVIDIA GeForce RTX 5060 Ti", 8),
            ("NVIDIA GeForce RTX 4060", 8),
            ("NVIDIA GeForce GTX 1630", 8),
            ("NVIDIA GeForce RTX 4080 SUPER", 16),
        ] {
            assert_eq!(largeur_native(nom), lignes, "{nom}");
        }
        assert_eq!(numero("NVIDIA RTX A4000", "RTX"), Some(4000));
    }

    #[test]
    fn un_lien_complet_est_conforme_et_un_lien_reduit_signale() {
        let mut profil = tour();
        assert_eq!(jouer(lien_pcie, &profil)[0].gravite, Gravite::Conforme);
        let lien = profil.lien_nvidia.as_mut().unwrap();
        (lien.gen_max, lien.largeur_max) = (3, 8);
        let constats = jouer(lien_pcie, &profil);
        assert_eq!(constats.len(), 2);
        assert_eq!(constats[0].gravite, Gravite::Attention);
        assert_eq!(constats[1].gravite, Gravite::Info);
        profil.cartes[1].nom = "NVIDIA GeForce RTX 4060".to_owned();
        assert_eq!(jouer(lien_pcie, &profil)[0].gravite, Gravite::Attention);
    }

    #[test]
    fn la_plateforme_du_resizable_bar_se_deduit_du_processeur() {
        for (nom, attendu) in [
            ("12th Gen Intel(R) Core(TM) i7-12700K", Some(true)),
            ("Intel(R) Core(TM) i5-10400F CPU @ 2.90GHz", Some(true)),
            ("Intel(R) Core(TM) Ultra 7 265K", Some(true)),
            ("AMD Ryzen 7 5800X3D 8-Core Processor", Some(true)),
            ("AMD Ryzen 9 7950X 16-Core Processor", Some(true)),
            ("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz", Some(false)),
            ("AMD Ryzen 5 2600 Six-Core Processor", Some(false)),
            ("AMD Ryzen 7 3700X 8-Core Processor", None),
            ("Intel(R) Xeon(R) W-2245 CPU", None),
        ] {
            assert_eq!(plateforme_resizable_bar(nom), attendu, "{nom}");
        }
    }

    #[test]
    fn un_resizable_bar_inactif_donne_les_trois_options_du_bios() {
        let mut profil = tour();
        profil.lien_nvidia.as_mut().unwrap().bar1_mio = 256;
        let constat = &jouer(resizable_bar, &profil)[0];
        assert_eq!(constat.gravite, Gravite::Attention);
        assert!(constat.bios);
        assert!(constat.etapes.iter().any(|e| e.starts_with("3. ")));
        // Une RTX 20 ne le gère pas : rien à dire.
        profil.cartes[1].nom = "NVIDIA GeForce RTX 2070".to_owned();
        assert!(jouer(resizable_bar, &profil).is_empty());
    }

    #[test]
    fn le_conseil_dlss_suit_la_carte() {
        let mut profil = tour();
        assert!(jouer(dlss, &profil)[0].titre.contains("les plus récents"));
        profil.cartes[1].nom = "NVIDIA GeForce RTX 3070".to_owned();
        assert!(jouer(dlss, &profil)[0].titre.contains("préréglage K"));
        profil.cartes[1].nom = "NVIDIA GeForce GTX 1660 SUPER".to_owned();
        assert!(jouer(dlss, &profil)[0].titre.contains("indisponible"));
    }

    #[test]
    fn l_age_du_pilote_se_juge() {
        let mut profil = tour();
        for (annee, gravite) in [(2026, Gravite::Conforme), (2025, Gravite::Attention)] {
            profil.cartes[1].date_pilote =
                time::Date::from_calendar_date(annee, time::Month::September, 1).ok();
            assert_eq!(jouer(pilote, &profil)[0].gravite, gravite, "{annee}");
        }
    }
}
