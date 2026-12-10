//! La mémoire vive : sa vitesse par rapport à celle du kit, et la répartition sur les canaux.

use super::{Constat, Contexte, Gravite};
use crate::lecture::VITESSES;
use crate::profil::Barrette;

/// Le nombre fait des chiffres qui commencent à `depart`, et sa longueur.
fn nombre(octets: &[u8], depart: usize) -> (u32, usize) {
    octets
        .iter()
        .skip(depart)
        .take_while(|c| c.is_ascii_digit())
        .fold((0, 0), |(valeur, longueur), c| {
            (
                valeur.saturating_mul(10).saturating_add(u32::from(c - b'0')),
                longueur + 1,
            )
        })
}

/// La vitesse pour laquelle le kit est vendu, déduite de sa référence : CMK32GX5M2B6000C36 → 6000,
/// F5-6000J3038F16G → 6000, KF560C36BBE-16 → 6000, CP16G60C36U5B → 6000.
fn vitesse_du_kit(reference: &str) -> Option<u32> {
    let reference = reference.trim().to_ascii_uppercase();
    let octets = reference.as_bytes();
    // Un nombre de quatre chiffres isolé qui correspond à une vitesse vendue.
    let isole = (0..octets.len())
        .filter(|&i| i == 0 || !octets.get(i - 1).is_some_and(u8::is_ascii_digit))
        .map(|i| nombre(octets, i))
        .find(|(valeur, longueur)| *longueur == 4 && VITESSES.contains(valeur));
    if let Some((valeur, _)) = isole {
        return Some(valeur);
    }
    // Kingston (KF560, KVR32, HX436) et Crucial (…G60C36…) : deux chiffres, en centaines.
    let code = (0..octets.len()).find_map(|i| {
        let suite = octets.get(i..)?;
        let prefixe = if [&b"KF4"[..], b"KF5", b"HX4", b"HX5", b"KVR"]
            .iter()
            .any(|p| suite.starts_with(p))
        {
            3
        } else if suite.first().is_some_and(u8::is_ascii_digit) && suite.get(1) == Some(&b'G') {
            2
        } else {
            return None;
        };
        let [dizaine, unite, apres, ensuite] = *suite.get(prefixe..)?.first_chunk::<4>()?;
        let suit = apres == b'C' || (apres.is_ascii_uppercase() && ensuite.is_ascii_digit());
        (dizaine.is_ascii_digit() && unite.is_ascii_digit() && suit)
            .then(|| u32::from(dizaine - b'0') * 10 + u32::from(unite - b'0'))
    })?;
    // 26 → 2666, 29 → 2933.
    [0, 66, 33]
        .into_iter()
        .map(|reste| code * 100 + reste)
        .find(|v| VITESSES.contains(v))
}

/// Le nombre de barrettes du kit d'origine : CMT32GX5M2B5200C40 → 2, F5-6000J3038F16GX2 → 2, KF560C36BBEK2-32 → 2.
fn taille_du_kit(reference: &str) -> Option<u32> {
    let reference = reference.trim().to_ascii_uppercase();
    let octets = reference.as_bytes();
    let barrettes = |c: u8| (b'1'..=b'8').contains(&c).then(|| u32::from(c - b'0'));
    (0..octets.len()).find_map(|i| match octets.get(i..)? {
        [b'X', b'4' | b'5', b'M', n, lettre, ..] if lettre.is_ascii_uppercase() => barrettes(*n),
        [chiffre, b'G', b'X', n, reste @ ..]
            if chiffre.is_ascii_digit() && !reste.first().is_some_and(u8::is_ascii_alphanumeric) =>
        {
            barrettes(*n)
        }
        [b'K', n, b'-', reste @ ..] if !reste.is_empty() && reste.iter().all(u8::is_ascii_digit) => {
            barrettes(*n)
        }
        _ => None,
    })
}

/// Barrettes sans profil XMP ou EXPO : Kingston ValueRAM, Crucial standard, Samsung, SK hynix, Micron.
fn jedec_seulement(reference: &str) -> bool {
    match reference.trim().to_ascii_uppercase().as_bytes() {
        [b'K', b'V', b'R', ..] => true,
        [b'C', b'T', c, ..] => c.is_ascii_digit(),
        [b'M', b'3', a, b, ..] => (b'2'..=b'9').contains(a) && b.is_ascii_digit(),
        [b'H', b'M', b'A' | b'C', c, ..] => c.is_ascii_alphanumeric(),
        [b'M', b'T', b'A' | b'C', c, ..] => c.is_ascii_digit(),
        _ => false,
    }
}

/// Ce qui suit `mot`, séparateurs passés.
fn apres<'a>(texte: &'a str, mot: &str) -> Option<&'a str> {
    let (_, suite) = texte.split_once(mot)?;
    Some(suite.trim_start_matches([' ', '\t', '_', '-']))
}

/// Le canal d'une barrette, d'après son emplacement : DIMM_A2 → « A », ChannelB-DIMM0 → « B »,
/// Controller1-ChannelA-DIMM0 → « 1A » (le contrôleur compte).
fn canal(emplacement: &str, banque: &str) -> Option<String> {
    let lettre = |c: char| ('A'..='H').contains(&c);
    [emplacement, banque].into_iter().find_map(|texte| {
        let texte = texte.to_ascii_uppercase();
        let controleur = apres(&texte, "CONTROLLER")
            .and_then(|s| s.chars().next())
            .filter(char::is_ascii_digit)
            .map(String::from)
            .unwrap_or_default();
        // « CHANNELB », sans autre lettre ensuite.
        let nomme = apres(&texte, "CHANNEL").and_then(|s| {
            let mut c = s.chars();
            let canal = c.next().filter(|c| lettre(*c))?;
            (!c.next().is_some_and(|c| c.is_ascii_uppercase())).then_some(canal)
        });
        // « DIMM_A2 », ou « A2 DIMM ».
        let dimm = apres(&texte, "DIMM").and_then(|s| {
            let mut c = s.chars();
            let canal = c.next().filter(|c| lettre(*c))?;
            c.next().filter(char::is_ascii_digit).map(|_| canal)
        });
        let devant = texte.split_once("DIMM").and_then(|(avant, _)| {
            let mut c = avant.trim_end_matches([' ', '\t', '_', '-']).chars().rev();
            c.next().filter(char::is_ascii_digit)?;
            let canal = c.next().filter(|c| lettre(*c))?;
            (!c.next().is_some_and(|c| c.is_ascii_uppercase())).then_some(canal)
        });
        match nomme {
            Some(canal) => Some(format!("{controleur}{canal}")),
            None => dimm.or(devant).map(|canal| format!("{controleur}{canal}")),
        }
    })
}

/// Mémoire soudée (LPDDR) : souvent annoncée comme un seul module, avec plusieurs canaux internes.
fn soudee(barrette: &Barrette) -> bool {
    matches!(barrette.type_smbios, 27..=30 | 35)
}

/// La conduite à tenir avec quatre barrettes DDR5.
fn etapes_quatre_barrettes(intel: bool, profil: &str) -> Vec<String> {
    let mut etapes = vec![
        format!(
            "1. Dans le BIOS, laisser le profil {profil} désactivé et régler la fréquence de la RAM à la main, un cran au-dessus de la vitesse actuelle (ex. 4400 MT/s). Laisser timings et tensions en automatique."
        ),
        "2. Premier démarrage long, écran noir possible : la carte mère « entraîne » la mémoire. Patienter avant de couper.".to_owned(),
        "3. Tester la stabilité : une nuit de MemTest86, puis tes jeux habituels. Une RAM instable peut corrompre des fichiers sans planter.".to_owned(),
        "4. Si tout est stable, essayer le cran suivant (ex. 4800 MT/s). Au premier problème, revenir au cran précédent.".to_owned(),
    ];
    if intel {
        etapes.push("5. Pour aller plus loin (utilisateurs avertis) : tension VDD/VDDQ de la RAM sans dépasser 1,35 V, et tension System Agent (SA) fixée à la main vers 1,20-1,25 V (en automatique, elle monte souvent trop haut). Au-delà, risque d'abîmer le processeur avec le temps.".to_owned());
    }
    etapes
}

pub(super) fn vitesse(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let barrettes = &profil.memoire;
    let reglee = profil.vitesse_memoire();
    if barrettes.is_empty() || reglee == 0 {
        return;
    }
    let amd = profil.processeur.amd();
    let nom_du_profil = if amd { "EXPO" } else { "XMP" };
    // La vitesse du kit n'est sûre que si chaque barrette la dit.
    let kit = barrettes
        .iter()
        .map(|b| vitesse_du_kit(&b.reference))
        .collect::<Option<Vec<_>>>()
        .and_then(|v| v.into_iter().min());
    let ok =
        |titre: String, detail: String| Constat::nouveau("memory.speed", Gravite::Conforme, titre, detail);
    if profil.portable() {
        constats.push(ok(
            format!("RAM à {reglee} MT/s"),
            "PC portable : la vitesse de la RAM est fixée par le fabricant.".to_owned(),
        ));
        return;
    }
    let ddr5 = profil.generation_memoire() == "DDR5";
    let en_dessous = kit.filter(|k| *k > reglee + 100);
    let constat = match en_dessous {
        // Quatre barrettes DDR5 : une vitesse réduite est normale, pas forcément un oubli.
        Some(kit) if ddr5 && barrettes.len() >= 4 => {
            let tailles: Option<Vec<u32>> = barrettes.iter().map(|b| taille_du_kit(&b.reference)).collect();
            let melanges = tailles
                .and_then(|t| t.into_iter().max())
                .filter(|t| (*t as usize) < barrettes.len())
                .map(|t| format!(" Tes barrettes viennent de plusieurs kits de {t} : les mélanger augmente le risque d'instabilité."))
                .unwrap_or_default();
            let intel12 = if !amd && profil.processeur.nom.contains("12th Gen") {
                " Les Intel de 12e génération, les premiers à gérer la DDR5, sont les plus capricieux avec 4 barrettes."
            } else {
                ""
            };
            Constat::nouveau(
                "memory.speed",
                Gravite::Info,
                format!("RAM à {reglee} MT/s avec {} barrettes DDR5 (kit vendu pour {kit})", barrettes.len()),
                format!(
                    "Avec 4 barrettes DDR5 (deux par canal), le contrôleur mémoire du processeur et la carte mère tiennent nettement moins vite qu'avec 2 : les fabricants garantissent en général 3600 à 4000 MT/s dans ce cas, contre 6000 et plus avec 2 barrettes.{intel12}{melanges} Le profil {nom_du_profil} ({kit} MT/s) dépasse donc souvent ce que la plateforme tient : plantages, écrans bleus ou PC qui ne démarre plus sont fréquents, sans que la RAM soit défectueuse. Cette vitesse est normale. Gain à attendre en montant : quelques pour cent, surtout dans les jeux limités par le processeur ; presque rien quand la carte graphique limite (hautes définitions)."
                ),
            )
            .conseil(format!(
                "Le plus sûr : garder cette vitesse. Pour gagner un peu, monter la fréquence à la main par paliers plutôt que d'activer le profil {nom_du_profil} (étapes ci-dessous). Si 32 Go suffisent, ne garder que 2 barrettes : elles tiennent en général le profil {nom_du_profil} sans difficulté."
            ))
            .etapes(etapes_quatre_barrettes(!amd, nom_du_profil))
            .dans_le_bios()
        }
        Some(kit) if barrettes.iter().all(|b| jedec_seulement(&b.reference)) => Constat::nouveau(
            "memory.speed",
            Gravite::Info,
            format!("RAM à {reglee} MT/s (barrettes vendues pour {kit})"),
            format!("Ces barrettes n'ont pas de profil {nom_du_profil} : leur vitesse est bridée par le processeur ou la carte mère, ce qui est normal. Il n'y a rien à activer."),
        ),
        Some(kit) => Constat::nouveau(
            "memory.speed",
            Gravite::Attention,
            format!("RAM sous-exploitée : profil {nom_du_profil} probablement inactif"),
            format!("Configurée à {reglee} MT/s alors que les barrettes sont vendues pour {kit} MT/s."),
        )
        .conseil(format!("Activer le profil {nom_du_profil} dans le BIOS. En cas d'instabilité, essayer le profil 2 ou revenir au réglage précédent."))
        .etapes(contexte.etapes_de_la_plateforme("memory_profile"))
        .dans_le_bios(),
        None => {
            // Les vitesses de base d'une mémoire de jeu laissée sans profil.
            let de_base: [u32; 3] = if ddr5 {
                [4800, 5200, 5600]
            } else {
                [2133, 2400, 2666]
            };
            if kit.is_none() && de_base.contains(&reglee) {
                Constat::nouveau(
                    "memory.speed",
                    Gravite::Info,
                    format!("RAM à vitesse standard ({reglee} MT/s)"),
                    format!("Référence des barrettes non reconnue. Si elles sont vendues pour une vitesse plus élevée, le profil {nom_du_profil} est inactif."),
                )
                .conseil("Vérifier la vitesse indiquée sur la boîte ou l'étiquette des barrettes.")
                .etapes(contexte.etapes_de_la_plateforme("memory_profile"))
            } else {
                let detail = kit
                    .map(|k| format!("Conforme à la vitesse du kit ({k} MT/s)."))
                    .unwrap_or_default();
                ok(format!("RAM à {reglee} MT/s"), detail)
            }
        }
    };
    constats.push(constat);
}

pub(super) fn canaux(contexte: &Contexte<'_>, constats: &mut Vec<Constat>) {
    let profil = contexte.profil;
    let barrettes = &profil.memoire;
    if barrettes.is_empty() {
        return;
    }
    let constat =
        |gravite, titre: &str, detail: String| Constat::nouveau("memory.channel", gravite, titre, detail);
    if barrettes.iter().all(soudee) {
        constats.push(constat(
            Gravite::Conforme,
            "Mémoire soudée (LPDDR)",
            "Mémoire intégrée à la carte mère, organisée en plusieurs canaux par le fabricant : rien à ajouter ni à déplacer.".to_owned(),
        ));
        return;
    }
    if barrettes.len() == 1 {
        let (gravite, conseil) = if profil.portable() {
            (
                Gravite::Info,
                "Ajouter une seconde barrette identique si le portable a un emplacement libre.",
            )
        } else {
            (
                Gravite::Attention,
                "Ajouter une seconde barrette identique (idéalement un kit de deux).",
            )
        };
        constats.push(
            constat(
                gravite,
                "Une seule barrette : mode simple canal",
                "La bande passante mémoire est divisée par deux, ce qui pénalise surtout les jeux limités par le processeur.".to_owned(),
            )
            .conseil(conseil),
        );
        return;
    }
    // Un emplacement non interprétable : on ne conclut rien.
    let Some(mut canaux) = barrettes
        .iter()
        .map(|b| canal(&b.emplacement, &b.banque))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    canaux.sort_unstable();
    canaux.dedup();
    constats.push(if canaux.len() == 1 {
        let emplacements: Vec<&str> = barrettes.iter().map(|b| b.emplacement.as_str()).collect();
        constat(
            Gravite::Attention,
            "Barrettes dans le même canal : mode simple canal",
            format!("Emplacements détectés : {}.", emplacements.join(", ")),
        )
        .conseil("Déplacer les barrettes dans les emplacements conseillés par le manuel de la carte mère (souvent A2 et B2, les 2e et 4e en partant du processeur).")
    } else {
        constat(
            Gravite::Conforme,
            "Dual channel actif",
            format!("{} barrettes réparties sur plusieurs canaux.", barrettes.len()),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::super::essais::jouer;
    use super::*;
    use crate::profil::{Processeur, Profil};

    /// La tour : quatre barrettes de deux kits, sur un i7 de 12e génération.
    fn tour() -> Profil {
        Profil {
            memoire: [
                "Controller0-DIMMA1",
                "Controller0-DIMMA2",
                "Controller1-DIMMB1",
                "Controller1-DIMMB2",
            ]
            .into_iter()
            .map(|emplacement| Barrette {
                fabricant: "Corsair".to_owned(),
                reference: "CMT32GX5M2B5200C40".to_owned(),
                octets: 16 << 30,
                vitesse_annoncee: 4000,
                vitesse_reglee: 4000,
                type_smbios: 34,
                emplacement: emplacement.to_owned(),
                banque: "BANK".to_owned(),
            })
            .collect(),
            processeur: Processeur {
                nom: "12th Gen Intel(R) Core(TM) i7-12700K".to_owned(),
                fabricant: "GenuineIntel".to_owned(),
                ..Processeur::default()
            },
            ..Profil::default()
        }
    }

    #[test]
    fn la_vitesse_du_kit_se_lit_dans_la_reference() {
        for (reference, vitesse) in [
            ("CMK32GX5M2B6000C36", Some(6000)),
            ("F5-6000J3038F16G", Some(6000)),
            ("KF560C36BBE-16", Some(6000)),
            ("KF426C16BB/8", Some(2666)),
            ("CP16G60C36U5B", Some(6000)),
            ("CMT32GX5M2B5200C40", Some(5200)),
            ("M323R2GA3BB0-CQKOL", None),
            ("", None),
        ] {
            assert_eq!(vitesse_du_kit(reference), vitesse, "{reference}");
        }
    }

    #[test]
    fn la_taille_du_kit_se_lit_dans_la_reference() {
        assert_eq!(taille_du_kit("CMT32GX5M2B5200C40"), Some(2));
        assert_eq!(taille_du_kit("F5-6000J3038F16GX2-TZ5RK"), Some(2));
        assert_eq!(taille_du_kit("KF560C36BBEK2-32"), Some(2));
        assert_eq!(taille_du_kit("CT16G56C46U5"), None);
    }

    #[test]
    fn les_barrettes_sans_profil_sont_reconnues() {
        for (reference, jedec) in [
            ("KVR32N22S8/16", true),
            ("CT16G56C46U5", true),
            ("M323R2GA3BB0-CQKOL", true),
            ("HMCG78MEBUA081N", true),
            ("MTC8C1084S1UC48BA1", true),
            ("CMT32GX5M2B5200C40", false),
            ("F5-6000J3038F16G", false),
            ("KF560C36BBE-16", false),
            ("CP16G60C36U5B", false),
        ] {
            assert_eq!(jedec_seulement(reference), jedec, "{reference}");
        }
    }

    #[test]
    fn le_canal_se_lit_dans_le_nom_de_l_emplacement() {
        for (emplacement, banque, attendu) in [
            ("DIMM_A2", "", Some("A")),
            ("ChannelB-DIMM0", "", Some("B")),
            ("Controller1-ChannelA-DIMM0", "", Some("1A")),
            ("Controller0-DIMMA1", "BANK", Some("0A")),
            ("DIMM 0", "P0 CHANNEL B", Some("B")),
            ("B1 DIMM", "", Some("B")),
            ("DIMM 0", "BANK 0", None),
        ] {
            assert_eq!(
                canal(emplacement, banque).as_deref(),
                attendu,
                "{emplacement} {banque}"
            );
        }
    }

    #[test]
    fn la_tour_a_quatre_barrettes_recoit_une_explication_et_non_une_alerte() {
        let constats = jouer(vitesse, &tour());
        let [constat] = constats.as_slice() else {
            panic!("{constats:?}");
        };
        assert_eq!(constat.gravite, Gravite::Info);
        assert!(constat.titre.contains("kit vendu pour 5200"), "{}", constat.titre);
        for dit in ["3600 à 4000 MT/s", "12e génération", "plusieurs kits de 2"] {
            assert!(constat.detail.contains(dit), "{dit}");
        }
        assert!(
            constat
                .conseil
                .as_deref()
                .is_some_and(|c| c.contains("ne garder que 2 barrettes"))
        );
        assert_eq!(constat.etapes.len(), 5);
        assert!(constat.etapes[4].contains("1,35 V"));
        assert_eq!(etapes_quatre_barrettes(false, "EXPO").len(), 4);
        assert_eq!(jouer(canaux, &tour())[0].titre, "Dual channel actif");
    }

    #[test]
    fn deux_barrettes_sans_leur_profil_sont_a_corriger() {
        let mut profil = tour();
        profil.memoire.truncate(2);
        let constats = jouer(vitesse, &profil);
        assert_eq!(constats[0].gravite, Gravite::Attention);
        assert!(constats[0].bios && !constats[0].etapes.is_empty());
        // Le même emplacement pour les deux : un seul canal.
        profil.memoire[1].emplacement = "Controller0-DIMMA1".to_owned();
        assert_eq!(jouer(canaux, &profil)[0].gravite, Gravite::Attention);
    }

    #[test]
    fn une_seule_barrette_se_signale_sauf_si_la_memoire_est_soudee() {
        let mut profil = tour();
        profil.memoire.truncate(1);
        assert_eq!(jouer(canaux, &profil)[0].gravite, Gravite::Attention);
        profil.memoire[0].type_smbios = 35;
        assert_eq!(jouer(canaux, &profil)[0].gravite, Gravite::Conforme);
    }
}
