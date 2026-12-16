//! La limite de charge de la batterie, que le BIOS des portables Dell et HP laisse régler. Ailleurs, un conseil :
//! Aria n'installe ni ne pilote aucun pilote de fabricant (décision de la migration). Ici le modèle ; la lecture du
//! BIOS est dans `inventaire`, l'écriture dans la crate `reglages`.

use serde::{Deserialize, Serialize};

use crate::profil::Profil;

/// Une batterie qui reste pleine s'use, surtout au chaud.
pub const POURQUOI: &str = "Une batterie lithium-ion qui reste chargée à 100 %, surtout au chaud, perd sa capacité bien \
plus vite. C'est le cas d'un portable de jeu branché en permanence.";

/// Les fabricants dont Aria sait régler la limite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fabricant {
    Dell,
    Hp,
}

impl Fabricant {
    #[must_use]
    pub fn nom(self) -> &'static str {
        match self {
            Self::Dell => "Dell",
            Self::Hp => "HP",
        }
    }
}

/// Le fabricant du portable, s'il est de ceux qu'Aria sait régler.
#[must_use]
pub fn fabricant(constructeur: &str) -> Option<Fabricant> {
    let c = constructeur.trim().to_ascii_lowercase();
    if c.contains("dell") || c.contains("alienware") {
        Some(Fabricant::Dell)
    } else if c == "hp" || c.starts_with("hp ") || c.contains("hewlett") {
        Some(Fabricant::Hp)
    } else {
        None
    }
}

/// Le fabricant dont la limite reste à lire : un portable Dell ou HP dont le BIOS n'a rien dit. Sans les droits, ce
/// silence ne veut pas dire qu'il n'expose rien : à l'appelant de le savoir.
#[must_use]
pub fn a_lire(profil: &Profil) -> Option<Fabricant> {
    (profil.portable() && profil.limite_de_charge.is_none())
        .then(|| fabricant(&profil.machine.fabricant))
        .flatten()
}

/// Où régler la limite quand Aria ne le fait pas.
#[must_use]
pub fn conseil(constructeur: &str, modele: &str) -> &'static str {
    let c = constructeur.trim().to_ascii_lowercase();
    match fabricant(constructeur) {
        Some(Fabricant::Dell) => {
            "Dell Power Manager ou Dell Optimizer, sinon dans le BIOS (F2) : « Primary Battery Charge Configuration », \
             mode Custom, reprise à 50 % et arrêt à 80 %."
        }
        Some(Fabricant::Hp) => {
            "Dans le BIOS (F10) : « Battery Health Manager » → « Maximize My Battery Health » ; sur certains modèles, \
             « Battery Care Function »."
        }
        None if c.contains("asus") => "MyASUS ou Armoury Crate : « Battery Health Charging ».",
        None if c.contains("lenovo") && modele.to_ascii_lowercase().contains("thinkpad") => {
            "Lenovo Vantage : seuils de charge personnalisés de la batterie."
        }
        None if c.contains("lenovo") => "Lenovo Vantage : mode conservation.",
        None if c.contains("acer") => {
            "Acer Care Center, AcerSense ou NitroSense selon le modèle : « Battery Charge Limit » (80 %)."
        }
        None if c.contains("micro-star") || c == "msi" => {
            "MSI Center : « Battery Master » (plafond à 60 ou 80 %)."
        }
        None if c.contains("microsoft") => "Application Surface : mode de charge « Limiter à 80 % ».",
        None => {
            "Logiciel du fabricant ou BIOS : option de limite de charge (souvent 80 %), si le modèle en a une."
        }
    }
}

const PERSONNALISE: &str = "Custom";
const SUR_SECTEUR: &str = "PrimAcUse";
/// Au-delà, le seuil d'arrêt ne ménage plus vraiment la batterie.
const ARRET_PROTECTEUR: u32 = 85;
/// L'écart que Dell impose entre reprise et arrêt.
const ECART: u32 = 5;

/// Les noms des attributs du BIOS Dell.
pub const DELL_MODE: &str = "PrimaryBattChargeCfg";
pub const DELL_REPRISE: &str = "CustomChargeStart";
pub const DELL_ARRET: &str = "CustomChargeStop";

/// Le mode de charge d'un BIOS Dell. Les seuils ne comptent qu'en mode personnalisé.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeDell {
    pub mode: String,
    pub reprise: u32,
    pub arret: u32,
}

impl ModeDell {
    #[must_use]
    pub fn recommande() -> Self {
        Self {
            mode: PERSONNALISE.to_owned(),
            reprise: 50,
            arret: 80,
        }
    }

    fn personnalise(&self) -> bool {
        self.mode.eq_ignore_ascii_case(PERSONNALISE)
    }

    #[must_use]
    pub fn protege(&self) -> bool {
        (self.personnalise() && self.arret <= ARRET_PROTECTEUR) || self.mode.eq_ignore_ascii_case(SUR_SECTEUR)
    }

    /// La valeur gardée par les sauvegardes : `Custom:50-80`, ou le nom du mode.
    #[must_use]
    pub fn brut(&self) -> String {
        if self.personnalise() {
            format!("{PERSONNALISE}:{}-{}", self.reprise, self.arret)
        } else {
            self.mode.clone()
        }
    }

    /// Relit une valeur gardée ; `None` si elle est illisible ou hors des bornes de Dell.
    #[must_use]
    pub fn depuis_brut(brut: &str) -> Option<Self> {
        let brut = brut.trim();
        let Some((mode, seuils)) = brut.split_once(':') else {
            let nom = !brut.is_empty() && brut.len() <= 32 && brut.bytes().all(|o| o.is_ascii_alphanumeric());
            return (nom && !brut.eq_ignore_ascii_case(PERSONNALISE)).then(|| Self {
                mode: brut.to_owned(),
                ..Self::default()
            });
        };
        let (reprise, arret) = seuils.split_once('-')?;
        let lu = Self {
            mode: PERSONNALISE.to_owned(),
            reprise: reprise.parse().ok()?,
            arret: arret.parse().ok()?,
        };
        (mode.eq_ignore_ascii_case(PERSONNALISE) && lu.seuils_permis()).then_some(lu)
    }

    fn seuils_permis(&self) -> bool {
        (50..=95).contains(&self.reprise)
            && (55..=100).contains(&self.arret)
            && self.reprise + ECART <= self.arret
    }

    #[must_use]
    pub fn affiche(&self) -> String {
        match self.mode.to_ascii_lowercase().as_str() {
            "custom" => format!("Personnalisée, de {} à {} %", self.reprise, self.arret),
            "primacuse" => "Principalement sur secteur".to_owned(),
            "standard" => "Standard, jusqu'à 100 %".to_owned(),
            "express" => "Charge rapide, jusqu'à 100 %".to_owned(),
            "adaptive" => "Adaptative (le BIOS ajuste selon l'usage)".to_owned(),
            "auto" => "Automatique (le BIOS ajuste selon l'usage)".to_owned(),
            _ => self.mode.clone(),
        }
    }

    /// Les écritures qui mènent de ce mode à `cible`, dans un ordre où Dell n'en refuse aucune.
    #[must_use]
    pub fn etapes(&self, cible: &Self) -> Vec<(&'static str, String)> {
        let mut etapes = Vec::new();
        if cible.personnalise() {
            let reprise = (DELL_REPRISE, cible.reprise, self.reprise);
            let arret = (DELL_ARRET, cible.arret, self.arret);
            let ordre = if cible.reprise + ECART <= self.arret {
                [reprise, arret]
            } else {
                [arret, reprise]
            };
            etapes.extend(
                ordre
                    .into_iter()
                    .filter(|(_, voulu, actuel)| voulu != actuel)
                    .map(|(nom, voulu, _)| (nom, voulu.to_string())),
            );
        }
        if !self.mode.eq_ignore_ascii_case(&cible.mode) {
            etapes.push((DELL_MODE, cible.mode.clone()));
        }
        etapes
    }
}

/// Chez HP, seul le mode « Health » plafonne la charge.
#[must_use]
pub fn hp_protege(valeur: &str) -> bool {
    valeur.to_ascii_lowercase().contains("health")
}

#[must_use]
pub fn hp_affiche(valeur: &str) -> String {
    let v = valeur.to_ascii_lowercase();
    if v.contains("health") {
        "Santé de la batterie (charge plafonnée par le BIOS)".to_owned()
    } else if v.contains("duration") {
        "Autonomie maximale, jusqu'à 100 %".to_owned()
    } else if v.contains("manage") {
        "Gérée par HP (charge adaptative)".to_owned()
    } else {
        valeur.to_owned()
    }
}

/// Une valeur HP qu'on accepte de relire d'une sauvegarde ; le BIOS la confronte ensuite à ses propres choix.
#[must_use]
pub fn hp_recevable(valeur: &str) -> bool {
    !valeur.trim().is_empty() && valeur.len() <= 100 && valeur.chars().all(|c| !c.is_control())
}

/// Ce que le BIOS dit de la charge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimiteDeCharge {
    pub fabricant: Fabricant,
    /// La valeur à réécrire pour revenir à cet état.
    pub brut: String,
    pub affiche: String,
    pub protege: bool,
    /// La valeur qui ménage la batterie, si ce BIOS en propose une.
    pub recommandee: Option<String>,
    /// Pourquoi Aria ne peut pas écrire (mot de passe du BIOS).
    pub blocage: Option<String>,
    /// Chez Dell, les seuils en place, même hors mode personnalisé.
    pub dell: Option<ModeDell>,
}

impl LimiteDeCharge {
    #[must_use]
    pub fn chez_dell(mode: ModeDell, mot_de_passe: bool) -> Self {
        Self {
            fabricant: Fabricant::Dell,
            brut: mode.brut(),
            affiche: mode.affiche(),
            protege: mode.protege(),
            recommandee: Some(ModeDell::recommande().brut()),
            blocage: mot_de_passe.then(|| {
                "Mot de passe administrateur du BIOS posé : réglage à faire dans le BIOS (F2)".to_owned()
            }),
            dell: Some(mode),
        }
    }

    #[must_use]
    pub fn chez_hp(actuelle: &str, choix: &[String], mot_de_passe: bool) -> Self {
        Self {
            fabricant: Fabricant::Hp,
            brut: actuelle.to_owned(),
            affiche: hp_affiche(actuelle),
            protege: hp_protege(actuelle),
            recommandee: choix.iter().find(|c| hp_protege(c)).cloned(),
            blocage: mot_de_passe
                .then(|| "Mot de passe du BIOS posé : réglage à faire dans le BIOS (F10)".to_owned()),
            dell: None,
        }
    }
}

/// Lit la limite dans le BIOS ; `None` quand il ne l'expose pas à Windows.
#[cfg(windows)]
#[must_use]
pub fn lire(fabricant: Fabricant) -> Option<LimiteDeCharge> {
    crate::inventaire::charge::lire(fabricant)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dell(mode: &str, reprise: u32, arret: u32) -> ModeDell {
        ModeDell {
            mode: mode.to_owned(),
            reprise,
            arret,
        }
    }

    #[test]
    fn le_fabricant_se_reconnait() {
        for (nom, attendu) in [
            ("Dell Inc.", Some(Fabricant::Dell)),
            ("Alienware", Some(Fabricant::Dell)),
            ("HP", Some(Fabricant::Hp)),
            ("Hewlett-Packard", Some(Fabricant::Hp)),
            ("HPE Solutions", None),
            ("ASUSTeK COMPUTER INC.", None),
            ("LENOVO", None),
        ] {
            assert_eq!(fabricant(nom), attendu, "{nom}");
        }
        assert!(conseil("ASUSTeK COMPUTER INC.", "G14").contains("MyASUS"));
        assert!(conseil("LENOVO", "ThinkPad X1").contains("seuils"));
        assert!(conseil("Inconnu", "").contains("BIOS"));
    }

    #[test]
    fn seul_un_portable_dell_ou_hp_sans_reponse_reste_a_lire() {
        let mut profil = Profil::default();
        profil.machine.fabricant = "Dell Inc.".to_owned();
        assert_eq!(a_lire(&profil), None, "une tour n'a pas de batterie à ménager");
        profil.machine.genre = crate::profil::GenreMachine::Portable;
        assert_eq!(a_lire(&profil), Some(Fabricant::Dell));
        profil.limite_de_charge = Some(LimiteDeCharge::chez_dell(ModeDell::recommande(), false));
        assert_eq!(a_lire(&profil), None);
        profil.limite_de_charge = None;
        profil.machine.fabricant = "LENOVO".to_owned();
        assert_eq!(a_lire(&profil), None);
    }

    #[test]
    fn les_modes_dell_qui_menagent_la_batterie() {
        for (mode, attendu) in [
            (dell("Custom", 50, 80), true),
            (dell("Custom", 75, 85), true),
            (dell("Custom", 50, 90), false),
            (dell("PrimAcUse", 0, 0), true),
            (dell("Standard", 50, 80), false),
            (dell("Adaptive", 0, 0), false),
        ] {
            assert_eq!(mode.protege(), attendu, "{mode:?}");
        }
    }

    #[test]
    fn une_valeur_dell_gardee_se_relit_ou_se_refuse() {
        assert_eq!(
            ModeDell::depuis_brut("custom:60-90"),
            Some(dell("Custom", 60, 90))
        );
        assert_eq!(ModeDell::depuis_brut("Standard"), Some(dell("Standard", 0, 0)));
        for faux in [
            "",
            "Custom",
            "Custom:",
            "Custom:50",
            "Custom:40-80",
            "Custom:50-50",
            "Custom:50-101",
            "a b",
            "x:50-80",
        ] {
            assert_eq!(ModeDell::depuis_brut(faux), None, "{faux}");
        }
    }

    #[test]
    fn les_ecritures_dell_suivent_un_ordre_que_le_bios_accepte() {
        let cible = ModeDell::recommande();
        assert_eq!(
            dell("Standard", 50, 90).etapes(&cible),
            [(DELL_ARRET, "80".to_owned()), (DELL_MODE, "Custom".to_owned())]
        );
        assert_eq!(
            dell("Custom", 75, 90).etapes(&cible),
            [(DELL_REPRISE, "50".to_owned()), (DELL_ARRET, "80".to_owned())]
        );
        assert_eq!(
            dell("Custom", 50, 55).etapes(&dell("Custom", 60, 90)),
            [(DELL_ARRET, "90".to_owned()), (DELL_REPRISE, "60".to_owned())]
        );
        assert_eq!(
            cible.etapes(&dell("Standard", 0, 0)),
            [(DELL_MODE, "Standard".to_owned())]
        );
    }

    #[test]
    fn hp_prend_la_valeur_de_sante_parmi_les_choix_du_bios() {
        let choix = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let limite = LimiteDeCharge::chez_hp(
            "Maximize My Battery Duration",
            &choix(&["Maximize My Battery Duration", "Maximize My Battery Health"]),
            false,
        );
        assert!(!limite.protege);
        assert_eq!(limite.recommandee.as_deref(), Some("Maximize My Battery Health"));
        assert_eq!(
            LimiteDeCharge::chez_hp("Disable", &choix(&["Disable", "Enable"]), true).recommandee,
            None
        );
        assert!(!hp_protege("Let HP Manage My Battery Charging"));
        assert!(!hp_recevable("") && !hp_recevable("a\nb"));
    }
}
