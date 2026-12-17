//! La photographie du matériel. Chaque partie garde sa valeur vide si sa détection échoue.

use serde::{Serialize, Serializer};
use time::Date;

use crate::charge::{Fabricant, LimiteDeCharge};
use crate::demarrage::Programme;
use crate::lecture;
use crate::pilote::PiloteNvidia;

/// Une date au format AAAA-MM-JJ.
fn jour<S: Serializer>(date: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
    match date {
        Some(d) => s.serialize_str(&format!(
            "{:04}-{:02}-{:02}",
            d.year(),
            u8::from(d.month()),
            d.day()
        )),
        None => s.serialize_none(),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GenreMachine {
    #[default]
    Inconnu,
    Fixe,
    Portable,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Constructeur {
    Nvidia,
    Amd,
    Intel,
    #[default]
    Autre,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Support {
    #[default]
    Inconnu,
    Ssd,
    DisqueDur,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Bus {
    #[default]
    Autre,
    Nvme,
    Sata,
    Usb,
    Raid,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Demarrage {
    #[default]
    Inconnu,
    Ancien,
    Uefi,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Connexion {
    #[default]
    Inconnue,
    DisplayPort,
    Hdmi,
    Dvi,
    Vga,
    Interne,
    SansFil,
    Autre,
}

impl Connexion {
    /// Le nom à montrer ; `None` quand il n'y a rien à dire.
    #[must_use]
    pub fn nom(self) -> Option<&'static str> {
        match self {
            Self::DisplayPort => Some("DisplayPort"),
            Self::Hdmi => Some("HDMI"),
            Self::Dvi => Some("DVI"),
            Self::Vga => Some("VGA"),
            Self::Interne => Some("écran intégré"),
            Self::SansFil => Some("sans fil"),
            Self::Inconnue | Self::Autre => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GenreReseau {
    #[default]
    Ethernet,
    Wifi,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Systeme {
    pub nom: String,
    /// « 24H2 », « 25H2 »…
    pub version_affichee: String,
    pub version: String,
    pub build: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    pub fabricant: String,
    pub modele: String,
    pub genre: GenreMachine,
    pub batterie: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Processeur {
    pub nom: String,
    pub fabricant: String,
    pub coeurs: u32,
    pub fils: u32,
    pub frequence_max_mhz: u32,
    /// Cœurs performants et économes d'un processeur hybride ; zéro sinon.
    pub coeurs_performants: u32,
    pub coeurs_economes: u32,
    pub microcode: Option<u32>,
    /// Modèle CPUID : il distingue les puces d'un même nom commercial.
    pub modele_cpuid: Option<u32>,
}

impl Processeur {
    #[must_use]
    pub fn amd(&self) -> bool {
        self.fabricant.to_ascii_uppercase().contains("AMD")
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarteMere {
    pub fabricant: String,
    pub produit: String,
    pub bios_version: String,
    #[serde(serialize_with = "jour")]
    pub bios_date: Option<Date>,
}

/// L'état du micrologiciel vu depuis Windows ; `None` : illisible.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Micrologiciel {
    pub demarrage: Demarrage,
    pub secure_boot: Option<bool>,
    pub tpm_pret: Option<bool>,
    pub tpm_version: Option<String>,
    pub virtualisation: Option<bool>,
    pub integrite_memoire: Option<bool>,
}

/// Lien PCIe et Resizable BAR de la carte NVIDIA, d'après nvidia-smi ; zéro : inconnu.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LienNvidia {
    pub gen_actuelle: u32,
    /// Génération possible avec cette carte et cette carte mère.
    pub gen_max: u32,
    /// Génération que la carte seule accepte.
    pub gen_carte: u32,
    pub largeur_actuelle: u32,
    pub largeur_max: u32,
    /// Fenêtre BAR1 : 256 Mio veut dire que Resizable BAR est inactif.
    pub bar1_mio: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarteGraphique {
    pub nom: String,
    pub constructeur: Constructeur,
    pub vram_octets: u64,
    pub pilote: String,
    /// La version « commerciale » du pilote (610.88 chez NVIDIA).
    pub pilote_constructeur: Option<String>,
    #[serde(serialize_with = "jour")]
    pub date_pilote: Option<Date>,
    pub identifiant: String,
}

impl CarteGraphique {
    /// Puce graphique du processeur, qui partage la mémoire vive.
    #[must_use]
    pub fn integree(&self) -> bool {
        lecture::integree(&self.nom, self.constructeur)
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Barrette {
    pub fabricant: String,
    pub reference: String,
    pub octets: u64,
    /// Vitesse annoncée par la barrette (souvent sans son profil XMP ou EXPO).
    pub vitesse_annoncee: u32,
    pub vitesse_reglee: u32,
    /// Type SMBIOS : 24 DDR3, 26 DDR4, 34 DDR5.
    pub type_smbios: u32,
    pub emplacement: String,
    pub banque: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disque {
    pub numero: u32,
    pub modele: String,
    pub support: Support,
    pub bus: Bus,
    pub octets: u64,
    pub lettres: Vec<char>,
    pub usure_pourcent: Option<u32>,
    pub temperature: Option<u32>,
    pub heures: Option<u64>,
    pub temperature_max: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ecran {
    /// Nom de la sortie pour Windows (`\\.\DISPLAY1`).
    pub sortie: String,
    pub nom: String,
    /// La carte qui pilote cet écran.
    pub carte: String,
    pub principal: bool,
    pub largeur: u32,
    pub hauteur: u32,
    pub frequence: u32,
    /// Fréquence maximale à la résolution en cours.
    pub frequence_max: u32,
    pub largeur_native: u32,
    pub hauteur_native: u32,
    pub connexion: Connexion,
    pub hdr_possible: Option<bool>,
    pub hdr_actif: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptateurReseau {
    pub nom: String,
    pub description: String,
    pub genre: GenreReseau,
    /// Vitesse négociée, en bits par seconde.
    pub bits_par_seconde: u64,
    pub norme_wifi: Option<String>,
    pub signal_wifi: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peripheriques {
    pub souris: Vec<String>,
    pub claviers: Vec<String>,
    pub manettes: Vec<String>,
    pub audio: Vec<String>,
    /// Imprimantes réelles ; `None` : illisible.
    pub imprimantes: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatWindows {
    pub redemarrage_attendu: Option<bool>,
    /// Points de restauration actifs sur le disque de Windows.
    pub protection_systeme: Option<bool>,
    /// Le disque de Windows (« C: »).
    pub disque_systeme: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilPareFeu {
    pub nom: String,
    pub actif: bool,
}

/// Le dernier correctif installé par Windows Update ; `None` : l'historique n'en montre aucun.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Correctifs {
    #[serde(serialize_with = "jour")]
    pub dernier: Option<Date>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Protections {
    pub pare_feu: Vec<ProfilPareFeu>,
    pub pare_feu_tiers: Option<String>,
    /// `None` : l'historique n'a pas été lu.
    pub correctifs: Option<Correctifs>,
}

/// Un dossier de jeux d'un lanceur.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BibliothequeDeJeux {
    pub lanceur: String,
    pub chemin: String,
}

/// La place sur un disque, en octets.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EspaceDisque {
    pub libre: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batterie {
    /// Capacité d'origine, en mWh ; zéro : illisible.
    pub capacite_origine: u64,
    pub capacite_pleine: u64,
    pub charge: Option<u32>,
    pub secteur: Option<bool>,
    pub cycles: Option<u32>,
}

impl Batterie {
    /// La capacité restante par rapport à l'origine, en pour cent.
    #[must_use]
    pub fn sante(&self) -> Option<u32> {
        (self.capacite_origine > 0 && self.capacite_pleine > 0).then(|| {
            let sante = 100.0 * self.capacite_pleine as f64 / self.capacite_origine as f64;
            // `as` borne un flottant à l'intervalle de l'entier.
            sante.round() as u32
        })
    }
}

/// Tout l'inventaire.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profil {
    pub systeme: Systeme,
    pub machine: Machine,
    pub carte_mere: CarteMere,
    pub micrologiciel: Micrologiciel,
    pub processeur: Processeur,
    pub cartes: Vec<CarteGraphique>,
    pub lien_nvidia: Option<LienNvidia>,
    pub memoire: Vec<Barrette>,
    pub disques: Vec<Disque>,
    pub ecrans: Vec<Ecran>,
    pub peripheriques: Peripheriques,
    pub reseau: Vec<AdaptateurReseau>,
    pub etat: EtatWindows,
    pub protections: Protections,
    pub batterie: Option<Batterie>,
    pub limite_de_charge: Option<LimiteDeCharge>,
    /// Le fabricant d'un portable dont la limite de charge ne se lit qu'avec les droits, et ne l'a pas été.
    pub limite_a_lire: Option<Fabricant>,
    /// Ce que le pilote NVIDIA a répondu ; absent sans carte NVIDIA.
    pub pilote_nvidia: Option<PiloteNvidia>,
    /// La limite de puissance de la carte NVIDIA (posée, d'usine) en milliwatts, quand elle est réglable.
    pub puissance_gpu: Option<(u32, u32)>,
    pub jeux: Vec<BibliothequeDeJeux>,
    /// Ce qui se lance à l'ouverture de session.
    pub demarrage: Vec<Programme>,
    pub espace_systeme: Option<EspaceDisque>,
    /// Ce qui n'a pas pu être détecté (rien de bloquant).
    pub avertissements: Vec<String>,
}

impl Profil {
    #[must_use]
    pub fn portable(&self) -> bool {
        self.machine.genre == GenreMachine::Portable
    }

    #[must_use]
    pub fn carte_nvidia(&self) -> Option<&CarteGraphique> {
        self.cartes
            .iter()
            .find(|c| c.constructeur == Constructeur::Nvidia)
    }

    #[must_use]
    pub fn memoire_octets(&self) -> u64 {
        self.memoire
            .iter()
            .fold(0, |total, b| total.saturating_add(b.octets))
    }

    #[must_use]
    pub fn generation_memoire(&self) -> &'static str {
        match self.memoire.first().map(|b| b.type_smbios) {
            Some(24) => "DDR3",
            Some(26) => "DDR4",
            Some(34) => "DDR5",
            _ => "Inconnue",
        }
    }

    /// Débit réglé en MT/s, le même partout (Mon PC, diagnostic, fiche), corrigé quand le BIOS le donne en MHz.
    #[must_use]
    pub fn vitesse_memoire(&self) -> u32 {
        let lente = self.memoire.iter().map(|b| b.vitesse_reglee).min().unwrap_or(0);
        lecture::vitesse_normalisee(lente, self.generation_memoire())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_vitesse_de_la_memoire_est_celle_de_la_plus_lente_en_mts() {
        let barrette = |vitesse| Barrette {
            vitesse_reglee: vitesse,
            type_smbios: 26,
            octets: 8 << 30,
            ..Barrette::default()
        };
        let profil = Profil {
            memoire: vec![barrette(1800), barrette(1600)],
            ..Profil::default()
        };
        assert_eq!(profil.vitesse_memoire(), 3200);
        assert_eq!(profil.generation_memoire(), "DDR4");
        assert_eq!(profil.memoire_octets(), 16 << 30);
        assert_eq!(Profil::default().vitesse_memoire(), 0);
    }

    #[test]
    fn la_sante_d_une_batterie_demande_les_deux_capacites() {
        let mut batterie = Batterie {
            capacite_origine: 50_000,
            capacite_pleine: 41_000,
            ..Batterie::default()
        };
        assert_eq!(batterie.sante(), Some(82));
        batterie.capacite_origine = 0;
        assert_eq!(batterie.sante(), None);
    }

    #[test]
    fn les_dates_partent_au_format_aaaa_mm_jj() {
        let carte = CarteMere {
            bios_date: Date::from_calendar_date(2025, time::Month::March, 7).ok(),
            ..CarteMere::default()
        };
        let json = serde_json::to_string(&carte).unwrap_or_default();
        assert!(json.contains("\"biosDate\":\"2025-03-07\""), "{json}");
    }
}
