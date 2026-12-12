//! Les vérifications du PC. Elles ne lisent que l'inventaire : elles ne touchent à rien et se testent sans Windows.
//!
//! Pas encore ici : G-SYNC et l'accès au pilote (page NVIDIA), l'overclock de NVIDIA App et la limite de puissance
//! (réglage GPU).

pub mod bios;
mod graphique;
mod memoire;
mod systeme;

use serde::Serialize;
use time::Date;

use self::bios::Guide;
use crate::profil::Profil;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gravite {
    /// Conforme.
    #[default]
    Conforme,
    /// Pour information.
    Info,
    /// À corriger.
    Attention,
    /// À corriger sans attendre.
    Critique,
}

/// Le résultat d'une vérification.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Constat {
    pub id: &'static str,
    pub titre: String,
    pub gravite: Gravite,
    pub detail: String,
    pub conseil: Option<String>,
    pub etapes: Vec<String>,
    /// La correction se fait dans le BIOS : l'appli propose d'y redémarrer.
    pub bios: bool,
}

impl Constat {
    fn nouveau(
        id: &'static str,
        gravite: Gravite,
        titre: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            id,
            titre: titre.into(),
            gravite,
            detail: detail.into(),
            ..Self::default()
        }
    }

    fn conseil(mut self, conseil: impl Into<String>) -> Self {
        self.conseil = Some(conseil.into());
        self
    }

    fn etapes(mut self, etapes: impl IntoIterator<Item = String>) -> Self {
        self.etapes = etapes.into_iter().collect();
        self
    }

    fn dans_le_bios(mut self) -> Self {
        self.bios = true;
        self
    }
}

/// Ce dont les vérifications se servent.
pub(crate) struct Contexte<'a> {
    pub(crate) profil: &'a Profil,
    pub(crate) bios: &'a Guide,
    pub(crate) aujourd_hui: Date,
}

impl Contexte<'_> {
    /// Les étapes BIOS d'une option propre à la plateforme (« memory_profile » → « memory_profile.amd »).
    pub(crate) fn etapes_de_la_plateforme(&self, option: &str) -> Vec<String> {
        let plateforme = if self.profil.processeur.amd() {
            "amd"
        } else {
            "intel"
        };
        self.bios.etapes(&format!("{option}.{plateforme}"))
    }
}

/// Maintenant, à l'heure locale quand Windows la donne.
#[must_use]
pub fn maintenant() -> time::OffsetDateTime {
    time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc())
}

/// La date d'aujourd'hui.
#[must_use]
pub fn aujourd_hui() -> Date {
    maintenant().date()
}

/// Les jours d'une date à une autre.
pub(crate) fn jours(de: Date, a: Date) -> i64 {
    i64::from(a.to_julian_day() - de.to_julian_day())
}

/// « 07/03/2025 ».
pub(crate) fn date_fr(date: Date) -> String {
    format!("{:02}/{:02}/{}", date.day(), u8::from(date.month()), date.year())
}

/// Toutes les vérifications, dans l'ordre logique : matériel, micrologiciel, logiciel.
#[must_use]
pub fn diagnostiquer(profil: &Profil, guide: &Guide, aujourd_hui: Date) -> Vec<Constat> {
    let contexte = Contexte {
        profil,
        bios: guide,
        aujourd_hui,
    };
    let verifications: [fn(&Contexte<'_>, &mut Vec<Constat>); 23] = [
        graphique::branchement_des_ecrans,
        graphique::connexion_des_ecrans,
        systeme::microcode,
        memoire::vitesse,
        memoire::canaux,
        graphique::lien_pcie,
        graphique::resizable_bar,
        graphique::dlss,
        systeme::mode_de_demarrage,
        systeme::securite,
        systeme::pare_feu,
        systeme::correctifs,
        systeme::processeur,
        systeme::version_du_bios,
        graphique::pilote,
        graphique::acces_au_pilote,
        graphique::g_sync,
        graphique::puissance_gpu,
        systeme::ssd,
        systeme::stockage,
        systeme::reseau_et_etat,
        systeme::demarrage,
        systeme::limite_de_charge,
    ];
    let mut constats = Vec::new();
    for verifier in verifications {
        verifier(&contexte, &mut constats);
    }
    constats
}

#[cfg(test)]
pub(crate) mod essais {
    //! De quoi construire un contexte dans les tests des vérifications.

    use time::{Date, Month};

    use super::*;

    pub(crate) fn aujourd_hui() -> Date {
        Date::from_calendar_date(2026, Month::November, 3).unwrap()
    }

    /// Joue une vérification sur un profil.
    pub(crate) fn jouer(verification: fn(&Contexte<'_>, &mut Vec<Constat>), profil: &Profil) -> Vec<Constat> {
        let guide = Guide::pour(&profil.carte_mere.fabricant, &mut Vec::new());
        let contexte = Contexte {
            profil,
            bios: &guide,
            aujourd_hui: aujourd_hui(),
        };
        let mut constats = Vec::new();
        verification(&contexte, &mut constats);
        constats
    }

    #[test]
    fn un_pc_illisible_ne_fait_pas_echouer_le_diagnostic() {
        let guide = Guide::pour("", &mut Vec::new());
        let constats = diagnostiquer(&Profil::default(), &guide, aujourd_hui());
        assert!(constats.iter().all(|c| !c.titre.is_empty()));
        assert!(
            constats.iter().all(|c| c.gravite < Gravite::Attention),
            "{constats:#?}"
        );
    }
}
