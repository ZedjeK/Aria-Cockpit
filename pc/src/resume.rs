//! La fiche du PC en quelques rubriques lisibles, la même pour la page « Mon PC » et la fiche HTML.

use serde::Serialize;

use crate::catalogue;
use crate::diagnostic::bios::Guide;
use crate::profil::{Bus, Demarrage, Disque, GenreReseau, Profil, Support};

/// Une rubrique : « Processeur », son nom, puis des précisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rubrique {
    pub titre: String,
    pub principal: String,
    pub details: Vec<String>,
}

fn rubrique(titre: &str, principal: impl Into<String>, details: Vec<String>) -> Rubrique {
    Rubrique {
        titre: titre.to_owned(),
        principal: principal.into(),
        details: details.into_iter().filter(|d| !d.is_empty()).collect(),
    }
}

/// Un nombre à une décimale, à la française, sans « ,0 » inutile.
fn court(valeur: f64) -> String {
    let texte = format!("{valeur:.1}");
    texte.strip_suffix(".0").unwrap_or(&texte).replace('.', ",")
}

/// Une quantité de mémoire en Gio (« 16 Go ») ; « ? » si inconnue.
#[must_use]
pub fn go(octets: u64) -> String {
    if octets == 0 {
        return "?".to_owned();
    }
    format!("{} Go", court(octets as f64 / f64::from(1_u32 << 30)))
}

/// La taille d'un disque, comme les fabricants la comptent.
#[must_use]
pub fn taille_disque(octets: u64) -> String {
    if octets >= 1_000_000_000_000 {
        format!("{} To", court(octets as f64 / 1e12))
    } else {
        format!("{:.0} Go", octets as f64 / 1e9)
    }
}

/// Un débit réseau.
#[must_use]
pub fn debit(bits_par_seconde: u64) -> String {
    if bits_par_seconde >= 1_000_000_000 {
        format!("{} Gb/s", court(bits_par_seconde as f64 / 1e9))
    } else {
        format!("{:.0} Mb/s", bits_par_seconde as f64 / 1e6)
    }
}

/// Usure, température et heures d'un disque, quand il les donne.
#[must_use]
pub fn sante(disque: &Disque) -> String {
    let mut parties = Vec::new();
    if let Some(usure) = disque.usure_pourcent {
        parties.push(format!("usure {usure} %"));
    }
    if let Some(temperature) = disque.temperature {
        parties.push(format!("{temperature} °C"));
    }
    if let Some(heures) = disque.heures {
        let chiffres = heures.to_string();
        let groupes = chiffres
            .chars()
            .rev()
            .enumerate()
            .fold(String::new(), |mut texte, (rang, c)| {
                if rang > 0 && rang % 3 == 0 {
                    texte.push(' ');
                }
                texte.push(c);
                texte
            });
        let heures: String = groupes.chars().rev().collect();
        parties.push(format!("{heures} h de fonctionnement"));
    }
    parties.join(" · ")
}

/// Le nom sans les marques « (R) » et « (TM) ».
fn net(nom: &str) -> String {
    nom.replace("(R)", "")
        .replace("(TM)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn etat(valeur: Option<bool>) -> &'static str {
    match valeur {
        Some(true) => "actif",
        Some(false) => "inactif",
        None => "?",
    }
}

fn processeur(profil: &Profil) -> Rubrique {
    let cpu = &profil.processeur;
    let mut details = vec![if cpu.coeurs_performants > 0 {
        format!(
            "{} P-cores + {} E-cores · {} threads",
            cpu.coeurs_performants, cpu.coeurs_economes, cpu.fils
        )
    } else {
        format!("{} cœurs · {} threads", cpu.coeurs, cpu.fils)
    }];
    if cpu.frequence_max_mhz > 0 {
        let ghz = f64::from(cpu.frequence_max_mhz) / 1000.0;
        details.push(format!(
            "Fréquence de base {} GHz",
            format!("{ghz:.2}").replace('.', ",")
        ));
    }
    if let Some(microcode) = cpu.microcode {
        details.push(format!("Microcode 0x{microcode:X}"));
    }
    rubrique("Processeur", net(&cpu.nom), details)
}

fn graphique(profil: &Profil) -> Rubrique {
    let principale = profil.carte_nvidia().or_else(|| profil.cartes.first());
    let mut details = Vec::new();
    if let Some(carte) = principale {
        let nvidia = profil.carte_nvidia().is_some_and(|n| std::ptr::eq(n, carte));
        let modele = nvidia.then(|| catalogue::trouver(&carte.nom)).flatten();
        if !carte.integree() {
            let genre = modele
                .as_ref()
                .map(|m| format!(" {}", m.memoire.join(" ou ")))
                .unwrap_or_default();
            details.push(format!("{} de mémoire vidéo{genre}", go(carte.vram_octets)));
        }
        if let Some(modele) = &modele {
            let portable = if modele.segment == "laptop" {
                " · portable"
            } else {
                ""
            };
            details.push(format!("{}{portable} · {}", modele.architecture(), modele.dlss()));
        }
        details.push(format!(
            "Pilote {}",
            carte.pilote_constructeur.as_deref().unwrap_or(&carte.pilote)
        ));
        if nvidia && let Some(lien) = &profil.lien_nvidia {
            let rebar = match lien.bar1_mio {
                0 => "?",
                1..=256 => "inactif",
                _ => "actif",
            };
            details.push(format!(
                "PCIe Gen{} x{} · Resizable BAR {rebar}",
                lien.gen_max, lien.largeur_max
            ));
        }
    }
    details.extend(
        profil
            .cartes
            .iter()
            .filter(|c| principale.is_none_or(|p| !std::ptr::eq(p, *c)))
            .map(|c| {
                let integree = if c.integree() { " (intégrée)" } else { "" };
                format!("Aussi : {}{integree}", net(&c.nom))
            }),
    );
    let nom = principale.map_or_else(|| "Non détectée".to_owned(), |c| net(&c.nom));
    rubrique("Carte graphique", nom, details)
}

fn memoire(profil: &Profil) -> Rubrique {
    let mut details = vec![format!(
        "{} barrette(s) · {} MT/s",
        profil.memoire.len(),
        profil.vitesse_memoire()
    )];
    if let Some(barrette) = profil.memoire.first() {
        details.push(
            format!("{} {}", barrette.fabricant, barrette.reference)
                .trim()
                .to_owned(),
        );
    }
    rubrique(
        "Mémoire",
        format!("{} {}", go(profil.memoire_octets()), profil.generation_memoire()),
        details,
    )
}

fn ecrans(profil: &Profil) -> Rubrique {
    let mut ecrans: Vec<_> = profil.ecrans.iter().collect();
    ecrans.sort_by_key(|e| !e.principal);
    let plusieurs = ecrans.len() > 1;
    let mut details = Vec::new();
    for ecran in &ecrans {
        let prefixe = if plusieurs {
            format!("{} : ", ecran.nom)
        } else {
            String::new()
        };
        details.push(format!(
            "{prefixe}{} × {} · {} Hz (max {})",
            ecran.largeur, ecran.hauteur, ecran.frequence, ecran.frequence_max
        ));
        let hdr = match (ecran.hdr_actif, ecran.hdr_possible) {
            (Some(true), _) => Some("HDR actif"),
            (_, Some(true)) => Some("HDR disponible"),
            _ => None,
        };
        let lien: Vec<_> = [ecran.connexion.nom(), hdr].into_iter().flatten().collect();
        details.push(lien.join(" · "));
        details.push(format!("Branché sur {}", net(&ecran.carte)));
    }
    rubrique(
        if plusieurs { "Écrans" } else { "Écran" },
        ecrans.first().map_or("Non détecté", |e| e.nom.as_str()),
        details,
    )
}

fn carte_mere(profil: &Profil, guide: &Guide) -> Rubrique {
    let carte = &profil.carte_mere;
    let firmware = &profil.micrologiciel;
    let bios = carte.bios_date.map_or_else(
        || format!("BIOS {}", carte.bios_version),
        |d| {
            format!(
                "BIOS {} du {:02}/{:02}/{}",
                carte.bios_version,
                d.day(),
                u8::from(d.month()),
                d.year()
            )
        },
    );
    let demarrage = match firmware.demarrage {
        Demarrage::Uefi => "UEFI",
        Demarrage::Ancien => "Ancien mode (Legacy)",
        Demarrage::Inconnu => "Démarrage ?",
    };
    let tpm = if firmware.tpm_pret == Some(true) {
        firmware.tpm_version.as_deref().unwrap_or("actif")
    } else {
        etat(firmware.tpm_pret)
    };
    rubrique(
        "Carte mère",
        {
            let marque = if guide.est_generique() {
                &carte.fabricant
            } else {
                &guide.marque.nom
            };
            format!("{marque} {}", carte.produit).trim().to_owned()
        },
        vec![
            bios,
            format!(
                "{demarrage} · Secure Boot {} · TPM {tpm}",
                etat(firmware.secure_boot)
            ),
        ],
    )
}

fn stockage(profil: &Profil) -> Rubrique {
    let total = profil
        .disques
        .iter()
        .fold(0_u64, |t, d| t.saturating_add(d.octets));
    let mut details = Vec::new();
    for disque in &profil.disques {
        let lettres: String = disque.lettres.iter().map(|l| format!("{l}: ")).collect();
        let genre = match (disque.support, disque.bus) {
            (_, Bus::Nvme) => "SSD NVMe",
            (Support::Ssd, _) => "SSD",
            (Support::DisqueDur, _) => "Disque dur",
            (_, Bus::Usb) => "USB",
            _ => "Disque",
        };
        details.push(format!(
            "{lettres}{} · {genre} · {}",
            disque.modele,
            taille_disque(disque.octets)
        ));
        details.push(sante(disque));
    }
    let principal = if profil.disques.is_empty() {
        "Non détecté".to_owned()
    } else {
        format!("{} disque(s) · {}", profil.disques.len(), taille_disque(total))
    };
    rubrique("Stockage", principal, details)
}

fn reseau(profil: &Profil) -> Rubrique {
    let genre = |g| match g {
        GenreReseau::Ethernet => "Ethernet",
        GenreReseau::Wifi => "Wi-Fi",
    };
    let principal = profil.reseau.first().map_or_else(
        || "Non connecté".to_owned(),
        |a| format!("{} · {}", genre(a.genre), debit(a.bits_par_seconde)),
    );
    let mut details = Vec::new();
    for (rang, adaptateur) in profil.reseau.iter().enumerate() {
        if rang > 0 {
            details.push(format!(
                "Aussi : {} · {}",
                genre(adaptateur.genre),
                debit(adaptateur.bits_par_seconde)
            ));
        }
        details.push(adaptateur.description.clone());
        if adaptateur.genre == GenreReseau::Wifi {
            let signal = adaptateur.signal_wifi.map(|s| format!("signal {s} %"));
            let wifi: Vec<_> = [adaptateur.norme_wifi.clone(), signal]
                .into_iter()
                .flatten()
                .collect();
            details.push(wifi.join(" · "));
        }
    }
    rubrique("Réseau", principal, details)
}

fn systeme(profil: &Profil) -> Rubrique {
    let genre = if profil.portable() {
        "PC portable"
    } else {
        "PC fixe"
    };
    let mut details = vec![format!("Build {} · {genre}", profil.systeme.build)];
    if let Some(protection) = profil.etat.protection_systeme {
        details.push(format!(
            "Points de restauration : {}",
            if protection { "actifs" } else { "désactivés" }
        ));
    }
    if profil.etat.redemarrage_attendu == Some(true) {
        details.push("Redémarrage en attente".to_owned());
    }
    if let Some(manette) = profil.peripheriques.manettes.first() {
        details.push(format!("Manette : {manette}"));
    }
    let nom = format!("{} {}", profil.systeme.nom, profil.systeme.version_affichee);
    rubrique("Système", nom.trim(), details)
}

fn batterie(profil: &Profil) -> Option<Rubrique> {
    let batterie = profil.batterie.as_ref().filter(|_| profil.portable())?;
    let charge = batterie.charge.map(|c| format!("{c} %"));
    let secteur = batterie
        .secteur
        .map(|s| if s { "sur secteur" } else { "sur batterie" }.to_owned());
    let principal: Vec<_> = [charge, secteur].into_iter().flatten().collect();
    let principal = if principal.is_empty() {
        "État inconnu".to_owned()
    } else {
        principal.join(" · ")
    };
    let mut details = Vec::new();
    if let Some(sante) = batterie.sante() {
        let wh = |mwh: u64| court(mwh as f64 / 1000.0);
        details.push(format!(
            "Santé {sante} % · {} Wh sur {} Wh d'origine",
            wh(batterie.capacite_pleine),
            wh(batterie.capacite_origine)
        ));
    }
    if let Some(cycles) = batterie.cycles {
        details.push(format!("{cycles} cycles de charge"));
    }
    if batterie.secteur == Some(false) {
        details.push(
            "Sur batterie, la carte graphique est bridée : branche-le avant de jouer ou de mesurer"
                .to_owned(),
        );
    }
    Some(rubrique("Batterie", principal, details))
}

/// Les rubriques, dans l'ordre de la page.
#[must_use]
pub fn rubriques(profil: &Profil, guide: &Guide) -> Vec<Rubrique> {
    let mut toutes = vec![
        processeur(profil),
        graphique(profil),
        memoire(profil),
        carte_mere(profil, guide),
        stockage(profil),
        ecrans(profil),
        reseau(profil),
        systeme(profil),
    ];
    toutes.extend(batterie(profil));
    toutes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profil::{Barrette, Batterie, CarteGraphique, Constructeur, GenreMachine, LienNvidia};

    fn tour() -> Profil {
        Profil {
            cartes: vec![
                CarteGraphique {
                    nom: "Intel(R) UHD Graphics 770".to_owned(),
                    constructeur: Constructeur::Intel,
                    ..CarteGraphique::default()
                },
                CarteGraphique {
                    nom: "NVIDIA GeForce RTX 4080 SUPER".to_owned(),
                    constructeur: Constructeur::Nvidia,
                    vram_octets: 16 << 30,
                    pilote_constructeur: Some("621.40".to_owned()),
                    ..CarteGraphique::default()
                },
            ],
            lien_nvidia: Some(LienNvidia {
                gen_max: 4,
                largeur_max: 16,
                bar1_mio: 16384,
                ..LienNvidia::default()
            }),
            memoire: vec![
                Barrette {
                    octets: 16 << 30,
                    vitesse_reglee: 5200,
                    type_smbios: 34,
                    fabricant: "Corsair".to_owned(),
                    reference: "CMT32GX5M2B5200C40".to_owned(),
                    ..Barrette::default()
                };
                2
            ],
            ..Profil::default()
        }
    }

    fn rubrique_nommee(profil: &Profil, titre: &str) -> Option<Rubrique> {
        rubriques(profil, &Guide::pour("", &mut Vec::new()))
            .into_iter()
            .find(|r| r.titre == titre)
    }

    #[test]
    fn la_carte_nvidia_passe_devant_la_puce_du_processeur() {
        let carte = rubrique_nommee(&tour(), "Carte graphique").unwrap();
        assert_eq!(carte.principal, "NVIDIA GeForce RTX 4080 SUPER");
        assert_eq!(
            carte.details,
            [
                "16 Go de mémoire vidéo GDDR6X",
                "Ada Lovelace (RTX 40) · DLSS + génération d'images",
                "Pilote 621.40",
                "PCIe Gen4 x16 · Resizable BAR actif",
                "Aussi : Intel UHD Graphics 770 (intégrée)",
            ]
        );
    }

    #[test]
    fn la_memoire_dit_sa_taille_et_sa_vitesse() {
        let memoire = rubrique_nommee(&tour(), "Mémoire").unwrap();
        assert_eq!(memoire.principal, "32 Go DDR5");
        assert_eq!(memoire.details[0], "2 barrette(s) · 5200 MT/s");
    }

    #[test]
    fn la_batterie_n_apparait_que_sur_un_portable() {
        let mut profil = Profil {
            batterie: Some(Batterie {
                charge: Some(60),
                secteur: Some(false),
                ..Batterie::default()
            }),
            ..Profil::default()
        };
        assert_eq!(rubrique_nommee(&profil, "Batterie"), None);
        profil.machine.genre = GenreMachine::Portable;
        let batterie = rubrique_nommee(&profil, "Batterie").unwrap();
        assert_eq!(batterie.principal, "60 % · sur batterie");
        assert!(batterie.details[0].contains("bridée"));
    }

    #[test]
    fn un_pc_illisible_donne_quand_meme_ses_rubriques() {
        let rubriques = rubriques(&Profil::default(), &Guide::pour("", &mut Vec::new()));
        assert_eq!(rubriques.len(), 8);
        assert!(rubriques.iter().any(|r| r.principal == "Non détecté"));
    }

    #[test]
    fn les_tailles_se_disent_a_la_francaise() {
        assert_eq!(go(0), "?");
        assert_eq!(go(16 << 30), "16 Go");
        assert_eq!(taille_disque(2_000_398_934_016), "2 To");
        assert_eq!(taille_disque(500_107_862_016), "500 Go");
        assert_eq!(debit(2_500_000_000), "2,5 Gb/s");
        let disque = Disque {
            usure_pourcent: Some(3),
            heures: Some(12_345),
            ..Disque::default()
        };
        assert_eq!(sante(&disque), "usure 3 % · 12 345 h de fonctionnement");
    }
}
