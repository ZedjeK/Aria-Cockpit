//! Ce que l'assistant montre : un titre, un texte, des chiffres et les boutons permis. La page ne décide de rien.

use serde::{Deserialize, Serialize};

use super::verdict::Avis;

/// La réponse de la personne à un écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choix {
    OuvrirNvidia,
    Verifier,
    Continuer,
    Fermer,
    Oui,
    Non,
    GarderCePalier,
    PlusPrudent,
    Refaire,
    TesterMemoire,
    BaisserLesWatts,
    Terminer,
    RetourEquilibre,
    Valider,
    GarderAuDemarrage,
    GarderJusquAuRedemarrage,
    VoirLeRapport,
    EnregistrerProfil,
    ToutAnnuler,
}

impl Choix {
    #[must_use]
    pub fn libelle(self) -> &'static str {
        match self {
            Self::OuvrirNvidia => "Ouvrir NVIDIA App",
            Self::Verifier => "Vérifier à nouveau",
            Self::Continuer => "Continuer quand même",
            Self::Fermer => "Fermer",
            Self::Oui => "Oui, continuer",
            Self::Non => "Non, c'est trop",
            Self::GarderCePalier => "Garder ce palier et terminer",
            Self::PlusPrudent => "Passer à un palier plus prudent",
            Self::Refaire => "Refaire la mesure",
            Self::TesterMemoire => "Tester la mémoire",
            Self::BaisserLesWatts => "Baisser les watts",
            Self::Terminer => "Terminer",
            Self::RetourEquilibre => "Revenir à Équilibre",
            Self::Valider => "Valider 15 min (conseillé)",
            Self::GarderAuDemarrage => "Garder au démarrage",
            Self::GarderJusquAuRedemarrage => "Garder jusqu'au redémarrage",
            Self::VoirLeRapport => "Voir le rapport",
            Self::EnregistrerProfil => "Enregistrer dans Mes profils",
            Self::ToutAnnuler => "Tout annuler",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bouton {
    pub choix: Choix,
    pub libelle: &'static str,
    pub principal: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Vue {
    #[default]
    Controle,
    Mesure,
    Verdict,
    Question,
    Termine,
}

/// Un chiffre clé, avec celui du départ pour comparer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tuile {
    pub titre: &'static str,
    pub valeur: String,
    pub unite: &'static str,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alerte {
    pub titre: String,
    pub detail: String,
    pub conseil: &'static str,
}

/// Où en est l'assistant dans son parcours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Avancement {
    #[default]
    Controles,
    Depart,
    Paliers,
    Memoire,
    Validation,
    Fin,
}

/// Une étape jugée, telle que le tableau des résultats la montre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ligne {
    pub etape: String,
    pub reglage: String,
    /// Images par seconde, ou débit de la mémoire.
    pub mesure: String,
    pub watts: String,
    pub temperature: String,
    pub verdict: &'static str,
    /// `reference`, `bon`, `refus` ou `neutre`, pour la couleur.
    pub ton: &'static str,
    /// Pourquoi l'étape est refusée ; vide sinon.
    pub cause: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ecran {
    /// « Équilibre », « Économie » ou « Performance ».
    pub mode: &'static str,
    pub avancement: Avancement,
    pub resultats: Vec<Ligne>,
    pub vue: Vue,
    pub titre: String,
    /// La phrase principale, en grand.
    pub texte: String,
    /// L'explication ou la question qui la suit ; les sauts de ligne comptent.
    pub detail: String,
    /// Pendant une mesure : ce qu'elle fait, en une phrase.
    pub phrase: String,
    /// Pendant une mesure : le réglage en place.
    pub reglage: String,
    /// Les réserves sur ce passage (contrôles indisponibles, mémoire occupée…).
    pub notes: Vec<String>,
    pub tuiles: Vec<Tuile>,
    pub alertes: Vec<Alerte>,
    pub avis: Option<Avis>,
    pub boutons: Vec<Bouton>,
}

impl Ecran {
    #[must_use]
    pub fn nouveau(vue: Vue, titre: impl Into<String>, texte: impl Into<String>) -> Self {
        Self {
            vue,
            titre: titre.into(),
            texte: texte.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// Les boutons, le premier en bouton principal.
    #[must_use]
    pub fn boutons(mut self, choix: &[Choix]) -> Self {
        self.boutons = choix
            .iter()
            .enumerate()
            .map(|(rang, c)| Bouton {
                choix: *c,
                libelle: c.libelle(),
                principal: rang == 0,
            })
            .collect();
        self
    }

    #[must_use]
    pub fn propose(&self, choix: Choix) -> bool {
        self.boutons.iter().any(|b| b.choix == choix)
    }
}
