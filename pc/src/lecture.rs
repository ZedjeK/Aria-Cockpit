//! La lecture des textes et des octets que Windows et le pilote donnent. Des fonctions pures.

use time::{Date, Month};

use crate::profil::{Connexion, Constructeur};

/// Vitesses de mémoire vendues, en MT/s.
pub const VITESSES: [u32; 34] = [
    2133, 2400, 2666, 2800, 2933, 3000, 3200, 3333, 3466, 3600, 3733, 3800, 3866, 4000, 4133, 4266, 4400,
    4600, 4800, 5200, 5600, 6000, 6200, 6400, 6600, 6800, 7000, 7200, 7600, 7800, 8000, 8200, 8400, 8800,
];

/// Certains BIOS donnent la fréquence réelle (MHz) au lieu du débit (MT/s) : on la double sous le plancher de la
/// génération, puis on arrondit à la vitesse vendue la plus proche (1066 × 2 = 2132 → 2133).
#[must_use]
pub fn vitesse_normalisee(valeur: u32, generation: &str) -> u32 {
    if valeur == 0 {
        return 0;
    }
    let plancher = match generation {
        "DDR4" => 2133,
        "DDR5" => 3200,
        _ => 1400,
    };
    let vitesse = if valeur < plancher {
        valeur.saturating_mul(2)
    } else {
        valeur
    };
    VITESSES
        .into_iter()
        .min_by_key(|v| v.abs_diff(vitesse))
        .filter(|v| v.abs_diff(vitesse) <= 40)
        .unwrap_or(vitesse)
}

/// Les cinq nombres de la requête PCIe de nvidia-smi : génération actuelle, possible, largeur actuelle, possible,
/// génération de la carte. Zéro pour ce qui manque.
#[must_use]
pub fn lien_pcie(csv: &str) -> [u32; 5] {
    let mut valeurs = [0; 5];
    let ligne = csv.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    for (place, texte) in valeurs.iter_mut().zip(ligne.split(',')) {
        *place = texte.trim().parse().unwrap_or(0);
    }
    valeurs
}

/// La taille de la fenêtre BAR1 dans « nvidia-smi -q -d MEMORY », en Mio ; zéro si absente.
#[must_use]
pub fn bar1_mio(texte: &str) -> u32 {
    let mut lignes = texte.lines();
    if !lignes.any(|l| l.contains("BAR1")) {
        return 0;
    }
    lignes
        .take(4)
        .filter_map(|l| l.split_once(':'))
        .find(|(nom, _)| nom.trim().eq_ignore_ascii_case("Total"))
        .and_then(|(_, valeur)| valeur.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

/// La norme Wi-Fi et la qualité du signal, d'après « netsh wlan show interfaces » (français ou anglais).
#[must_use]
pub fn wifi(sortie: &str) -> (Option<String>, Option<u32>) {
    let norme = sortie
        .split("802.11")
        .skip(1)
        .find_map(|suite| {
            let code: String = suite.chars().take_while(char::is_ascii_alphabetic).collect();
            let code = code.to_ascii_lowercase();
            ["be", "ax", "ac", "n", "g", "a", "b"]
                .contains(&code.as_str())
                .then_some(code)
        })
        .map(|code| {
            let generation = match code.as_str() {
                "be" => "Wi-Fi 7",
                "ax" => "Wi-Fi 6/6E",
                "ac" => "Wi-Fi 5",
                "n" => "Wi-Fi 4",
                _ => return format!("802.11{code}"),
            };
            format!("{generation} (802.11{code})")
        });
    let signal = sortie.lines().find_map(|ligne| {
        let (nom, valeur) = ligne.split_once(':')?;
        if !nom.trim().eq_ignore_ascii_case("signal") {
            return None;
        }
        valeur.trim().strip_suffix('%')?.trim().parse().ok()
    });
    (norme, signal)
}

/// « Intel64 Family 6 Model 183 Stepping 1 » → 183.
#[must_use]
pub fn modele_cpuid(identifiant: &str) -> Option<u32> {
    let mut mots = identifiant.split_whitespace();
    mots.find(|m| *m == "Model")?;
    mots.next()?.parse().ok()
}

/// La révision du microcode dans la valeur « Update Revision » du registre.
#[must_use]
pub fn microcode(octets: &[u8]) -> Option<u32> {
    let ([bas, haut, ..], _) = octets.as_chunks::<4>() else {
        return None;
    };
    let (bas, haut) = (u32::from_le_bytes(*bas), u32::from_le_bytes(*haut));
    let revision = if haut != 0 { haut } else { bas };
    (revision != 0).then_some(revision)
}

/// Cœurs performants et économes, d'après les enregistrements de `GetLogicalProcessorInformationEx` (un par cœur) ;
/// (0, 0) si le processeur n'est pas hybride.
#[must_use]
pub fn types_de_coeurs(octets: &[u8]) -> (u32, u32) {
    let mot = |depart: usize| {
        octets
            .get(depart..depart + 4)
            .and_then(|o| o.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let mut classes = Vec::new();
    let mut depart = 0;
    while let (Some(genre), Some(taille), Some(&classe)) =
        (mot(depart), mot(depart + 4), octets.get(depart + 9))
    {
        if taille == 0 {
            break;
        }
        // 0 : un cœur de processeur.
        if genre == 0 {
            classes.push(classe);
        }
        depart += taille as usize;
    }
    let Some(&haute) = classes.iter().max() else {
        return (0, 0);
    };
    let performants = u32::try_from(classes.iter().filter(|c| **c == haute).count()).unwrap_or(0);
    let economes = u32::try_from(classes.len()).unwrap_or(0) - performants;
    if economes == 0 {
        (0, 0)
    } else {
        (performants, economes)
    }
}

/// La version NVIDIA dans celle de Windows : 32.0.15.6094 est le pilote 560.94.
#[must_use]
pub fn version_nvidia(windows: &str) -> Option<String> {
    let parties: Vec<&str> = windows.split('.').collect();
    let [_, _, avant, fin] = parties.as_slice() else {
        return None;
    };
    let chiffre = avant.chars().last()?;
    if fin.len() != 4 || !chiffre.is_ascii_digit() || !fin.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (majeur, mineur) = fin.split_at(2);
    Some(format!("{chiffre}{majeur}.{mineur}"))
}

/// Puce intégrée au processeur : chez Intel tout sauf les Arc dédiées, chez AMD tout sauf les RX et Pro W.
#[must_use]
pub fn integree(nom: &str, constructeur: Constructeur) -> bool {
    let mots: Vec<&str> = nom.split_whitespace().collect();
    match constructeur {
        // « Arc A770 », « Arc(TM) B580 » : une lettre et trois chiffres après « Arc ».
        Constructeur::Intel => !mots.windows(2).any(|paire| {
            matches!(paire, [arc, modele] if arc.starts_with("Arc")
                && modele.len() >= 4
                && modele.starts_with(['A', 'B'])
                && modele.chars().skip(1).take(3).all(|c| c.is_ascii_digit()))
        }),
        Constructeur::Amd => {
            let dediee = mots.contains(&"RX")
                || nom.contains("Pro W")
                || nom.contains("Radeon VII")
                || nom.contains("Vega 56")
                || nom.contains("Vega 64");
            !dediee
        }
        Constructeur::Nvidia | Constructeur::Autre => false,
    }
}

/// L'usure d'un disque : au-delà de 100 % reste vrai (le cas le plus grave) ; 255 veut dire « non fournie ».
#[must_use]
pub fn usure(brute: i64) -> Option<u32> {
    u32::try_from(brute).ok().filter(|u| *u < 255)
}

/// Le type de sortie vidéo de l'API « DisplayConfig ».
#[must_use]
pub fn connexion(technologie: i32) -> Connexion {
    match technologie {
        0 => Connexion::Vga,
        4 => Connexion::Dvi,
        5 => Connexion::Hdmi,
        // LVDS, DisplayPort et UDI intégrés (écran d'un portable), « interne ».
        6 | 11 | 13 | i32::MIN => Connexion::Interne,
        // DisplayPort externe, ou en tunnel USB-C.
        10 | 18 => Connexion::DisplayPort,
        15 => Connexion::SansFil,
        _ => Connexion::Autre,
    }
}

/// HDR (pris en charge, actif) d'après l'information « couleur avancée 2 » : la « couleur avancée » recouvre aussi la
/// gamme étendue en SDR, seuls le bit HDR et le mode actif HDR comptent.
#[must_use]
pub fn hdr(valeur: u32, mode_actif: i32) -> (Option<bool>, Option<bool>) {
    let possible = valeur & 0x10 != 0;
    (Some(possible), Some(possible && mode_actif == 2))
}

/// Sans l'information 2 : la couleur avancée active n'est du HDR que si la gamme étendue n'est pas forcée ; la prise
/// en charge reste inconnue.
#[must_use]
pub fn hdr_ancien(valeur: u32) -> (Option<bool>, Option<bool>) {
    let active = valeur & 0x2 != 0;
    let gamme_etendue = valeur & 0x4 != 0;
    if active && !gamme_etendue {
        (Some(true), Some(true))
    } else {
        (None, Some(false))
    }
}

/// Une date WMI (« 20250307000000.000000+000 ») : le jour seul.
#[must_use]
pub fn date_wmi(texte: &str) -> Option<Date> {
    let annee = texte.get(0..4)?.parse().ok()?;
    let mois = Month::try_from(texte.get(4..6)?.parse::<u8>().ok()?).ok()?;
    let jour = texte.get(6..8)?.parse().ok()?;
    Date::from_calendar_date(annee, mois, jour).ok()
}

/// Le pare-feu d'un profil : la stratégie l'emporte sur le réglage local, et rien veut dire actif.
#[must_use]
pub fn pare_feu_actif(strategie: Option<u32>, local: Option<u32>) -> bool {
    strategie.or(local).unwrap_or(1) != 0
}

/// Le volume figure-t-il dans la liste de la protection du système ?
#[must_use]
pub fn volume_liste(entrees: &[String], volume: &str) -> bool {
    let volume = volume.to_ascii_lowercase();
    entrees
        .iter()
        .any(|e| e.to_ascii_lowercase().starts_with(&volume))
}

/// Une imprimante réelle : ni PDF, XPS, OneNote ou fax, ni port virtuel.
#[must_use]
pub fn imprimante_reelle(nom: &str, port: &str) -> bool {
    let nom = nom.to_ascii_lowercase();
    let port = port.to_ascii_uppercase();
    !["pdf", "xps", "onenote", "fax", "send to", "envoyer vers"]
        .iter()
        .any(|mot| nom.contains(mot))
        && !["PORTPROMPT:", "NUL:", "SHRFAX:", "XPSPORT:", "FILE:"].contains(&port.as_str())
        && !port.starts_with("ONENOTE")
}

/// Définitions de l'antivirus et pilotes : des mises à jour, pas des correctifs.
const CATEGORIES_ECARTEES: [&str; 2] = [
    "E0789628-CE08-4437-BE74-2495B842F43B",
    "EBFC1FC5-71A4-4F7B-9ACA-3B9A503104A0",
];
/// Les articles de Microsoft Defender, qui sort presque chaque jour.
const ARTICLES_DEFENDER: [&str; 4] = ["2267602", "4052623", "2311978", "915597"];

/// Le numéro d'article d'une mise à jour : « KB5127936 », ou « 2267602 Ko » sur un Windows en français.
#[must_use]
pub fn article(titre: &str) -> Option<&str> {
    let mots: Vec<&str> = titre
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    let numero = |mot: &str| (6..=8).contains(&mot.len()) && mot.chars().all(|c| c.is_ascii_digit());
    mots.iter().enumerate().find_map(|(i, mot)| {
        // « KB5127936 », « KB 5127936 », « 2267602 Ko ».
        let suivant = mots.get(i + 1).copied();
        match mot.split_at_checked(2) {
            Some((kb, reste)) if kb.eq_ignore_ascii_case("KB") && numero(reste) => Some(reste),
            _ if mot.eq_ignore_ascii_case("KB") => suivant.filter(|s| numero(s)),
            _ => suivant
                .is_some_and(|s| s.eq_ignore_ascii_case("Ko"))
                .then_some(*mot)
                .filter(|m| numero(m)),
        }
    })
}

/// Une installation réussie d'un correctif de Windows : avec un numéro d'article, ni définition ni pilote.
#[must_use]
pub fn est_correctif(operation: i32, resultat: i32, categories: &[String], titre: &str) -> bool {
    // 1 : installation ; 2 : réussie ; 3 : réussie avec des erreurs.
    operation == 1
        && matches!(resultat, 2 | 3)
        && !categories
            .iter()
            .any(|c| CATEGORIES_ECARTEES.iter().any(|e| c.eq_ignore_ascii_case(e)))
        && article(titre).is_some_and(|a| !ARTICLES_DEFENDER.contains(&a))
}

/// Un chemin d'un lecteur de ce PC (« C:\\… ») : ni partage réseau, ni périphérique, ni chemin relatif.
#[must_use]
pub fn chemin_local(chemin: &str) -> bool {
    matches!(chemin.as_bytes(), [lettre, b':', b'\\' | b'/', ..] if lettre.is_ascii_alphabetic())
}

/// Les chemins « path » du fichier `libraryfolders.vdf` de Steam.
#[must_use]
pub fn chemins_steam(texte: &str) -> Vec<String> {
    texte
        .lines()
        .filter_map(|ligne| {
            // « "path"		"D:\\SteamLibrary" » : les morceaux entre guillemets, un sur deux.
            let mut morceaux = ligne.split('"').skip(1).step_by(2);
            let cle = morceaux.next()?;
            let valeur = morceaux.next()?;
            cle.eq_ignore_ascii_case("path")
                .then(|| valeur.replace(r"\\", r"\"))
                .filter(|v| !v.is_empty())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_vitesse_de_la_memoire_se_convertit_par_generation() {
        for (brute, generation, attendue) in [
            (1600, "DDR4", 3200),
            (1800, "DDR4", 3600),
            (1066, "DDR4", 2133),
            (3200, "DDR4", 3200),
            (2400, "DDR5", 4800),
            (4000, "DDR5", 4000),
            (5600, "DDR5", 5600),
            (0, "DDR5", 0),
        ] {
            assert_eq!(
                vitesse_normalisee(brute, generation),
                attendue,
                "{brute} {generation}"
            );
        }
    }

    #[test]
    fn le_lien_pcie_et_la_fenetre_bar1_se_lisent_dans_nvidia_smi() {
        assert_eq!(lien_pcie("1, 4, 16, 16, 5\n"), [1, 4, 16, 16, 5]);
        assert_eq!(lien_pcie("4, 4, 8, 16"), [4, 4, 8, 16, 0]);
        assert_eq!(lien_pcie("[N/A]"), [0; 5]);
        let memoire = "    FB Memory Usage\n        Total : 16376 MiB\n    BAR1 Memory Usage\n        Total                : 16384 MiB\n";
        assert_eq!(bar1_mio(memoire), 16384);
        assert_eq!(bar1_mio("rien"), 0);
    }

    #[test]
    fn la_norme_et_le_signal_wifi_se_lisent_en_francais_comme_en_anglais() {
        let sortie = "    Type de radio          : 802.11ax\n    Signal                 : 83 %\n";
        assert_eq!(wifi(sortie), (Some("Wi-Fi 6/6E (802.11ax)".to_owned()), Some(83)));
        assert_eq!(wifi("Radio type : 802.11g"), (Some("802.11g".to_owned()), None));
        assert_eq!(wifi(""), (None, None));
    }

    #[test]
    fn le_modele_et_le_microcode_du_processeur_se_lisent() {
        assert_eq!(modele_cpuid("Intel64 Family 6 Model 183 Stepping 1"), Some(183));
        assert_eq!(modele_cpuid("AMD64 Family 25 Model 33 Stepping 2"), Some(33));
        assert_eq!(modele_cpuid("Processeur inconnu"), None);
        assert_eq!(microcode(&[0, 0, 0, 0, 0x2F, 0x01, 0, 0]), Some(0x12F));
        assert_eq!(microcode(&[0x0C, 0, 0, 0, 0, 0, 0, 0]), Some(0x0C));
        assert_eq!(microcode(&[0; 8]), None);
        assert_eq!(microcode(&[1, 2]), None);
    }

    #[test]
    fn les_coeurs_d_un_processeur_hybride_se_comptent() {
        // Enregistrements de 12 octets : genre 0 (cœur), taille, drapeaux, classe d'efficacité.
        let coeur = |classe: u8| [0, 0, 0, 0, 12, 0, 0, 0, 0, classe, 0, 0];
        let octets: Vec<u8> = [coeur(1), coeur(1), coeur(0), coeur(0), coeur(0)].concat();
        assert_eq!(types_de_coeurs(&octets), (2, 3));
        assert_eq!(types_de_coeurs(&[coeur(0), coeur(0)].concat()), (0, 0));
        assert_eq!(types_de_coeurs(&[0; 12]), (0, 0));
    }

    #[test]
    fn la_version_nvidia_vient_de_celle_de_windows() {
        assert_eq!(version_nvidia("32.0.15.6094").as_deref(), Some("560.94"));
        assert_eq!(version_nvidia("32.0.16.1088").as_deref(), Some("610.88"));
        assert_eq!(version_nvidia("31.0.101.5522").as_deref(), Some("155.22"));
        assert_eq!(version_nvidia("1.2.3"), None);
    }

    #[test]
    fn les_puces_integrees_se_reconnaissent() {
        use Constructeur::{Amd, Intel, Nvidia};
        assert!(integree("Intel(R) UHD Graphics 770", Intel));
        assert!(integree("Intel(R) Arc(TM) Graphics", Intel));
        assert!(!integree("Intel(R) Arc(TM) B580 Graphics", Intel));
        assert!(integree("AMD Radeon(TM) Graphics", Amd));
        assert!(!integree("AMD Radeon RX 7800 XT", Amd));
        assert!(!integree("NVIDIA GeForce RTX 4080 SUPER", Nvidia));
    }

    #[test]
    fn une_usure_non_fournie_est_ecartee() {
        assert_eq!(usure(3), Some(3));
        assert_eq!(usure(110), Some(110));
        assert_eq!(usure(254), Some(254));
        assert_eq!(usure(255), None);
        assert_eq!(usure(-1), None);
    }

    #[test]
    fn les_sorties_video_se_classent() {
        for (technologie, attendue) in [
            (11, Connexion::Interne),
            (13, Connexion::Interne),
            (10, Connexion::DisplayPort),
            (18, Connexion::DisplayPort),
            (5, Connexion::Hdmi),
        ] {
            assert_eq!(connexion(technologie), attendue, "{technologie}");
        }
    }

    #[test]
    fn le_hdr_ne_se_confond_pas_avec_la_gamme_etendue() {
        assert_eq!(hdr(0xF3, 2), (Some(true), Some(true)));
        assert_eq!(hdr(0xC3, 1), (Some(false), Some(false)));
        assert_eq!(hdr(0x41, 0), (Some(false), Some(false)));
        assert_eq!(hdr(0x11, 0), (Some(true), Some(false)));
        assert_eq!(hdr(0x39, 0), (Some(true), Some(false)));
        assert_eq!(hdr_ancien(0x3), (Some(true), Some(true)));
        assert_eq!(hdr_ancien(0x7), (None, Some(false)));
        assert_eq!(hdr_ancien(0x1), (None, Some(false)));
    }

    #[test]
    fn seuls_les_correctifs_de_windows_comptent() {
        assert_eq!(article("Mise à jour cumulative (KB5127001)"), Some("5127001"));
        assert_eq!(
            article("Définitions – 2267602 Ko (version 1.463)"),
            Some("2267602")
        );
        assert_eq!(article("NVIDIA - Display - 32.0.15.9186"), None);
        assert!(est_correctif(
            1,
            2,
            &[],
            "2026-10 Mise à jour (KB5127936) (26300.9818)"
        ));
        assert!(!est_correctif(1, 4, &[], "Mise à jour (KB5130000)"));
        assert!(!est_correctif(2, 2, &[], "Mise à jour (KB5130000)"));
        assert!(!est_correctif(
            1,
            2,
            &[],
            "9NRZT3Q9R3DL-Microsoft.WindowsAppRuntime.2"
        ));
        assert!(!est_correctif(
            1,
            2,
            &[],
            "Microsoft Defender – 2267602 Ko (version 1.463)"
        ));
        let pilote = vec!["ebfc1fc5-71a4-4f7b-9aca-3b9a503104a0".to_owned()];
        assert!(!est_correctif(1, 2, &pilote, "Pilote Intel (KB5129999)"));
    }

    #[test]
    fn seul_un_chemin_local_est_lu() {
        assert!(chemin_local(r"c:\steam"));
        assert!(chemin_local("C:/Program Files (x86)/Steam"));
        for refuse in [r"\\serveur\partage", r"\\?\C:\x", "Steam", "C:", ""] {
            assert!(!chemin_local(refuse), "{refuse}");
        }
    }

    #[test]
    fn les_bibliotheques_de_steam_se_lisent() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n}";
        assert_eq!(chemins_steam(vdf), [r"C:\Steam"]);
        assert!(chemins_steam("rien").is_empty());
    }

    #[test]
    fn les_dates_pare_feu_volumes_et_imprimantes() {
        assert_eq!(
            date_wmi("20250307000000.000000+000"),
            Date::from_calendar_date(2025, Month::March, 7).ok()
        );
        assert_eq!(date_wmi("2025"), None);
        assert_eq!(date_wmi("20251399"), None);
        assert!(pare_feu_actif(None, None));
        assert!(pare_feu_actif(Some(1), Some(0)));
        assert!(!pare_feu_actif(Some(0), Some(1)));
        assert!(!pare_feu_actif(None, Some(0)));
        let entrees = vec![r"\\?\Volume{abc}\:Windows".to_owned()];
        assert!(volume_liste(&entrees, r"\\?\VOLUME{ABC}\"));
        assert!(!volume_liste(&entrees, r"\\?\Volume{def}\"));
        assert!(imprimante_reelle("Brother HL-L2350DW", "USB001"));
        assert!(!imprimante_reelle("Microsoft Print to PDF", "PORTPROMPT:"));
        assert!(!imprimante_reelle("OneNote (Desktop)", "nul:"));
    }
}
