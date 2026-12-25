//! Ce que l'assistant retient d'une exécution du banc d'essai : son rapport JSON et les règles qui disent si un palier
//! tient. Le banc tourne dans son propre processus : s'il fait planter le pilote, l'appli reste debout et le constate.

use serde::Deserialize;

const ARRIERE_PLAN_TOLERE_S: f64 = 5.0;
const ARRIERE_PLAN_PART: f64 = 0.02;
/// En dessous de cette charge, des FPS collés à une limite veulent dire « carte pas mesurée à fond ».
const PLEINE_CHARGE: f64 = 90.0;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Passe {
    pub secondes: f64,
    pub fps_moyen: f64,
    pub fps_median: f64,
    pub verifications: u32,
    pub erreurs_calcul: u32,
    pub pixels_differents: u64,
    pub arriere_plan_s: f64,
    pub plafond: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stabilite {
    pub auto_controle: bool,
    /// `reussi`, `attention` ou `echec`.
    pub statut: String,
    pub raisons: Vec<String>,
    pub pas_plus_rapide: bool,
    pub bande_passante_lecture_mediane_go_s: Option<f64>,
    /// La même au début du contrôle, avant que la carte chauffe.
    pub bande_passante_debut_go_s: Option<f64>,
    pub executions_calcul: u64,
    pub ecarts_calcul: u64,
    pub executions_tenseurs: u64,
    pub ecarts_tenseurs: u64,
    pub debit_tenseurs_tops: Option<f64>,
    pub tenseurs_non_testes: Option<String>,
    pub passes: u64,
    pub mots_faux: u64,
    pub cycles_transitions: u64,
    pub mots_faux_transitions: u64,
    pub ecarts_calcul_transitions: u64,
    pub changements_etat: Option<u32>,
    pub etats_observes: Vec<String>,
    #[serde(rename = "plageCoeurMHz")]
    pub plage_coeur_mhz: Option<String>,
    #[serde(rename = "plageMemoireMHz")]
    pub plage_memoire_mhz: Option<String>,
    pub avertissements: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rapport {
    /// `terminé`, `interrompu` ou `erreur`.
    pub statut: String,
    pub resultats: Vec<Passe>,
    pub erreurs: Vec<String>,
    pub remarques: Vec<String>,
    pub stabilite: Option<Stabilite>,
}

impl Rapport {
    /// Le rapport que le banc écrit sur sa sortie ; absent ou illisible, il s'est arrêté brutalement.
    #[must_use]
    pub fn lire(sortie: &str) -> Self {
        sortie
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('{'))
            .and_then(|l| serde_json::from_str(l).ok())
            .unwrap_or_else(|| {
                Self::manquant(
                    "Le banc d'essai s'est arrêté sans écrire son journal (plantage probable du pilote).",
                )
            })
    }

    /// Un rapport vide et terminé, auquel réunir des contrôles passés sans banc 3D.
    #[must_use]
    pub fn termine_vide() -> Self {
        Self {
            statut: "terminé".to_owned(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn manquant(pourquoi: &str) -> Self {
        Self {
            statut: "erreur".to_owned(),
            erreurs: vec![pourquoi.to_owned()],
            ..Self::default()
        }
    }

    #[must_use]
    pub fn termine(&self) -> bool {
        self.statut == "terminé"
    }

    #[must_use]
    pub fn interrompu(&self) -> bool {
        self.statut == "interrompu"
    }

    fn en_echec(&self) -> bool {
        !self.termine() && !self.interrompu()
    }

    /// La dernière passe : celle du rendu.
    #[must_use]
    pub fn passe(&self) -> Option<&Passe> {
        self.resultats.last()
    }

    /// Une image de contrôle différait de la référence : la carte calcule faux.
    #[must_use]
    pub fn erreurs_de_calcul(&self) -> bool {
        self.resultats.iter().any(|p| p.erreurs_calcul > 0)
    }

    /// Le pilote a lâché pendant le rendu, ou le banc s'est arrêté sans journal.
    #[must_use]
    pub fn pilote_lache(&self) -> bool {
        self.en_echec()
            && self.erreurs.iter().any(|e| {
                ["DXGI_ERROR", "ne répond plus", "journal", "s'est arrêté"]
                    .iter()
                    .any(|m| e.contains(m))
            })
    }

    /// Un contrôle de stabilité a trouvé un calcul faux ou une donnée relue fausse.
    #[must_use]
    pub fn controle_en_echec(&self) -> bool {
        self.stabilite
            .as_ref()
            .is_some_and(|s| !s.auto_controle && s.statut == "echec")
    }

    #[must_use]
    pub fn instable(&self) -> bool {
        self.erreurs_de_calcul() || self.pilote_lache() || self.controle_en_echec()
    }

    /// Plus de fréquence mémoire, pas plus de bande passante.
    #[must_use]
    pub fn pas_plus_rapide(&self) -> bool {
        self.stabilite.as_ref().is_some_and(|s| s.pas_plus_rapide)
    }

    /// L'auto-contrôle a retrouvé les erreurs injectées : les verdicts des contrôles sont fiables.
    #[must_use]
    pub fn auto_controle_reussi(&self) -> bool {
        self.termine()
            && self
                .stabilite
                .as_ref()
                .is_some_and(|s| s.auto_controle && s.statut == "reussi")
    }

    /// Le banc a passé trop de temps hors du premier plan : le pilote l'a bridé, la mesure est faussée.
    #[must_use]
    pub fn mesure_en_arriere_plan(&self) -> bool {
        self.passe()
            .is_some_and(|p| p.arriere_plan_s > ARRIERE_PLAN_TOLERE_S.max(p.secondes * ARRIERE_PLAN_PART))
    }

    /// FPS collés à une limite sans charge pleine : la carte n'a pas été mesurée.
    #[must_use]
    pub fn plafonne_sans_charge(&self, charge_moyenne: f64) -> bool {
        self.passe().is_some_and(|p| p.plafond.is_some()) && charge_moyenne < PLEINE_CHARGE
    }

    /// Le rendu et les contrôles d'un même palier : les contrôles d'abord (la dernière passe reste celle du rendu), le
    /// statut le plus grave, le dernier contrôle de stabilité.
    #[must_use]
    pub fn reunir(rendu: Self, controles: Vec<Self>) -> Self {
        let tous = controles.iter().chain([&rendu]);
        let statut = tous
            .clone()
            .find(|r| r.en_echec())
            .or_else(|| tous.clone().find(|r| r.interrompu()))
            .map_or_else(|| rendu.statut.clone(), |r| r.statut.clone());
        let stabilite = controles
            .iter()
            .rev()
            .find_map(|c| c.stabilite.clone())
            .or_else(|| rendu.stabilite.clone());
        Self {
            statut,
            resultats: controles
                .iter()
                .flat_map(|c| c.resultats.clone())
                .chain(rendu.resultats.clone())
                .collect(),
            erreurs: tous.clone().flat_map(|r| r.erreurs.clone()).collect(),
            remarques: tous.flat_map(|r| r.remarques.clone()).collect(),
            stabilite,
        }
    }
}

/// Un contrôle de stabilité du banc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controle {
    Calcul,
    Memoire,
    Tenseurs,
    Transitions,
    AutoControle,
}

impl Controle {
    fn option(self) -> &'static str {
        match self {
            Self::Calcul => "--calcul",
            Self::Memoire => "--vram",
            Self::Tenseurs => "--tenseurs",
            Self::Transitions => "--transitions",
            Self::AutoControle => "--auto-controle",
        }
    }
}

/// Les arguments d'une passe de rendu, après `--banc`.
#[must_use]
pub fn arguments_de_rendu(definition: u32, secondes: u32) -> Vec<String> {
    [
        "--qualite",
        "ultra",
        "--def",
        &definition.to_string(),
        "--duree",
        &secondes.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Les arguments d'un contrôle ; `precedent` : la bande passante du palier mémoire précédent, en Go/s.
#[must_use]
pub fn arguments_de_controle(controle: Controle, secondes: u32, precedent: Option<f64>) -> Vec<String> {
    let mut arguments = vec![
        controle.option().to_owned(),
        "--duree".to_owned(),
        secondes.to_string(),
    ];
    if let Some(debit) = precedent.filter(|_| controle == Controle::Memoire) {
        arguments.extend(["--precedent".to_owned(), format!("{debit:.1}")]);
    }
    arguments
}

/// La définition du banc d'après la hauteur de l'écran.
#[must_use]
pub fn definition_pour(hauteur: u32) -> u32 {
    match hauteur {
        2160.. => 2160,
        1440.. => 1440,
        _ => 1080,
    }
}

/// Plus lourde, pour charger une carte que la limite d'images bride ; `None` après la 4K.
#[must_use]
pub fn definition_suivante(definition: u32) -> Option<u32> {
    match definition {
        1080 => Some(1440),
        1440 => Some(2160),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_vrai_rapport_du_banc_se_lit() {
        let ecrit = aria_banc::passe::Rapport {
            statut: aria_banc::passe::TERMINE.to_owned(),
            resultats: vec![aria_banc::passe::Passe {
                erreurs_calcul: 2,
                arriere_plan_s: 8.0,
                plafond: Some("V-Sync".to_owned()),
                ..aria_banc::passe::Passe::default()
            }],
            stabilite: Some(aria_banc::stabilite::verdict::Stabilite {
                pas_plus_rapide: true,
                bande_passante_lecture_mediane_go_s: Some(668.0),
                ..aria_banc::stabilite::verdict::Stabilite::default()
            }),
            ..aria_banc::passe::Rapport::default()
        };
        let lu = Rapport::lire(&serde_json::to_string(&ecrit).unwrap());
        assert!(lu.termine() && lu.erreurs_de_calcul() && lu.instable());
        assert!(lu.mesure_en_arriere_plan() && lu.plafonne_sans_charge(50.0));
        assert!(lu.pas_plus_rapide() && lu.controle_en_echec());
        assert_eq!(
            lu.stabilite.and_then(|s| s.bande_passante_lecture_mediane_go_s),
            Some(668.0)
        );
    }

    #[test]
    fn un_banc_qui_meurt_sans_rien_ecrire_accuse_le_pilote() {
        let lu = Rapport::lire("");
        assert!(lu.pilote_lache() && lu.instable() && !lu.termine());
        let refus = Rapport::manquant("Option refusée.");
        assert!(!refus.pilote_lache());
    }

    #[test]
    fn reunir_garde_le_statut_le_plus_grave_et_la_passe_de_rendu() {
        let rapport = |statut: &str, fps: f64| Rapport {
            statut: statut.to_owned(),
            resultats: vec![Passe {
                fps_moyen: fps,
                ..Passe::default()
            }],
            ..Rapport::default()
        };
        let reuni = Rapport::reunir(rapport("terminé", 100.0), vec![rapport("interrompu", 0.0)]);
        assert!(reuni.interrompu());
        assert_eq!(reuni.passe().map(|p| p.fps_moyen), Some(100.0));
        assert!(Rapport::reunir(rapport("terminé", 1.0), vec![rapport("erreur", 0.0)]).en_echec());
    }

    #[test]
    fn les_arguments_et_les_definitions() {
        assert_eq!(
            arguments_de_rendu(1440, 125),
            ["--qualite", "ultra", "--def", "1440", "--duree", "125"]
        );
        assert_eq!(
            arguments_de_controle(Controle::Memoire, 120, Some(668.25)),
            ["--vram", "--duree", "120", "--precedent", "668.2"]
        );
        assert_eq!(arguments_de_controle(Controle::Calcul, 60, Some(1.0)).len(), 3);
        assert_eq!((definition_pour(1440), definition_pour(720)), (1440, 1080));
        assert_eq!(definition_suivante(2160), None);
    }
}
