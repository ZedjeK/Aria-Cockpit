//! Le réglage de la carte graphique : son état, les plages de la carte, et les fichiers où la 0.30 le notait
//! (`gpu-profile.json`, `profils.json`), repris tels quels. Rien ici ne parle au pilote.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Les bornes d'Aria, plus prudentes que celles de la carte (qui accepte ±1000 MHz).
pub const DECALAGE_COEUR_MAX: i32 = 300;
pub const DECALAGE_MEMOIRE_MIN: i32 = -500;
pub const DECALAGE_MEMOIRE_MAX: i32 = 1500;
pub const PLAFOND_MIN: u32 = 1200;

/// Ce qui est posé sur la carte. Un plafond à zéro veut dire « aucun ».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatGpu {
    pub puissance_mw: u32,
    pub plafond_mhz: u32,
    pub decalage_coeur: i32,
    pub decalage_memoire: i32,
    pub au_demarrage: bool,
}

impl EtatGpu {
    /// Le même réglage, que ce soit gardé au démarrage ou non.
    #[must_use]
    pub fn meme_reglage(&self, autre: &Self) -> bool {
        Self {
            au_demarrage: autre.au_demarrage,
            ..*self
        } == *autre
    }

    /// La forme gardée par les sauvegardes et les profils : `p=…;c=…;o=…;m=…;b=…`.
    #[must_use]
    pub fn brut(&self) -> String {
        format!(
            "p={};c={};o={};m={};b={}",
            self.puissance_mw,
            self.plafond_mhz,
            self.decalage_coeur,
            self.decalage_memoire,
            u8::from(self.au_demarrage)
        )
    }

    /// Relit la forme gardée ; `None` si la puissance manque ou si un nombre est illisible.
    #[must_use]
    pub fn depuis_brut(texte: &str) -> Option<Self> {
        if texte.len() > 120 {
            return None;
        }
        let mut etat = Self::default();
        for morceau in texte.split(';').filter(|m| !m.trim().is_empty()) {
            let (cle, valeur) = morceau.split_once('=')?;
            let valeur = valeur.trim();
            match cle.trim() {
                "p" => etat.puissance_mw = valeur.parse().ok()?,
                "c" => etat.plafond_mhz = valeur.parse().ok()?,
                "o" => etat.decalage_coeur = valeur.parse().ok()?,
                "m" => etat.decalage_memoire = valeur.parse().ok()?,
                "b" => etat.au_demarrage = valeur == "1",
                _ => return None,
            }
        }
        (etat.puissance_mw > 0).then_some(etat)
    }

    #[must_use]
    pub fn decrire(&self) -> String {
        let plafond = if self.plafond_mhz == 0 {
            "sans plafond".to_owned()
        } else {
            format!("plafond {} MHz", self.plafond_mhz)
        };
        format!(
            "{} W · {plafond} · GPU {:+} MHz · mémoire {:+} MHz{}",
            self.puissance_mw / 1000,
            self.decalage_coeur,
            self.decalage_memoire,
            if self.au_demarrage {
                " · au démarrage"
            } else {
                ""
            }
        )
    }
}

/// Ce que la carte accepte, tel que le pilote le dit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limites {
    pub puissance_min_mw: u32,
    pub puissance_max_mw: u32,
    pub puissance_usine_mw: u32,
    /// La fréquence de repos : borne basse du plafond, pour que la carte redescende.
    pub frequence_min: u32,
    pub frequence_max: u32,
    pub coeur_min: i32,
    pub coeur_max: i32,
    pub memoire_min: i32,
    pub memoire_max: i32,
    /// Plafond de fréquence : à partir de Turing.
    pub plafond_possible: bool,
    /// La limite de puissance est réglable (souvent verrouillée sur portable).
    pub puissance_reglable: bool,
}

impl Limites {
    #[must_use]
    pub fn decalage_coeur_possible(&self) -> bool {
        self.coeur_min != self.coeur_max
    }

    #[must_use]
    pub fn decalage_memoire_possible(&self) -> bool {
        self.memoire_min != self.memoire_max
    }

    /// Les valeurs d'usine : puissance par défaut, ni plafond ni décalage.
    #[must_use]
    pub fn usine(&self, puissance_de_repli: u32) -> EtatGpu {
        EtatGpu {
            puissance_mw: if self.puissance_usine_mw > 0 {
                self.puissance_usine_mw
            } else {
                puissance_de_repli
            },
            ..EtatGpu::default()
        }
    }

    /// Ces limites resserrées aux bornes d'Aria : ce que la page propose, et ce que la tâche de démarrage accepte.
    #[must_use]
    pub fn prudentes(&self) -> Self {
        Self {
            frequence_min: self.frequence_min.max(PLAFOND_MIN.saturating_sub(1)),
            coeur_min: self.coeur_min.max(-DECALAGE_COEUR_MAX),
            coeur_max: self.coeur_max.min(DECALAGE_COEUR_MAX),
            memoire_min: self.memoire_min.max(DECALAGE_MEMOIRE_MIN),
            memoire_max: self.memoire_max.min(DECALAGE_MEMOIRE_MAX),
            ..*self
        }
    }

    /// # Errors
    /// Une valeur sort de la plage, ou la carte ne sait pas la régler.
    pub fn permet(&self, etat: &EtatGpu) -> Result<(), String> {
        // Une puissance qui ne se règle pas n'est jamais posée : celle qu'un état garde (la valeur en vigueur quand il
        // a été noté, qui suit le mode du fabricant sur un portable) ne compte pas.
        if self.puissance_reglable
            && !(self.puissance_min_mw..=self.puissance_max_mw).contains(&etat.puissance_mw)
        {
            return Err(format!(
                "Limite de puissance hors plage ({} à {} W).",
                self.puissance_min_mw / 1000,
                self.puissance_max_mw / 1000
            ));
        }
        if etat.plafond_mhz != 0 && !self.plafond_possible {
            return Err(
                "Plafond de fréquence indisponible sur cette carte (il faut une RTX 20 ou plus récente)."
                    .to_owned(),
            );
        }
        if etat.plafond_mhz != 0
            && (etat.plafond_mhz <= self.frequence_min || etat.plafond_mhz > self.frequence_max)
        {
            return Err(format!(
                "Plafond de fréquence hors plage ({} à {} MHz).",
                self.frequence_min + 1,
                self.frequence_max
            ));
        }
        if !(self.coeur_min..=self.coeur_max).contains(&etat.decalage_coeur) {
            return Err(format!(
                "Décalage GPU hors plage ({} à {} MHz).",
                self.coeur_min, self.coeur_max
            ));
        }
        if !(self.memoire_min..=self.memoire_max).contains(&etat.decalage_memoire) {
            return Err(format!(
                "Décalage mémoire hors plage ({} à {} MHz).",
                self.memoire_min, self.memoire_max
            ));
        }
        Ok(())
    }
}

/// La carte réglée et son pilote : un réglage ne vaut que pour elle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identite {
    pub nom: String,
    pub uuid: String,
    pub pilote: String,
}

/// `gpu-profile.json` : le réglage posé par Aria et celui d'avant, au format de la 0.30.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ReglagePose {
    pub origin: String,
    pub current: String,
    pub applied_at: String,
    pub gpu_uuid: String,
    pub gpu_name: String,
}

impl ReglagePose {
    #[must_use]
    pub fn pour_une_autre_carte(&self, carte: &Identite) -> bool {
        !self.gpu_uuid.is_empty()
            && !carte.uuid.is_empty()
            && !self.gpu_uuid.eq_ignore_ascii_case(&carte.uuid)
    }

    #[must_use]
    pub fn actuel(&self) -> Option<EtatGpu> {
        EtatGpu::depuis_brut(&self.current)
    }

    #[must_use]
    pub fn pose_le(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(&self.applied_at, &Rfc3339).ok()
    }

    /// Un réglage essayé sans être gardé au démarrage ne survit pas au redémarrage.
    #[must_use]
    pub fn efface_par_redemarrage(&self, demarrage: OffsetDateTime) -> bool {
        matches!((self.actuel(), self.pose_le()), (Some(etat), Some(le)) if !etat.au_demarrage && le < demarrage)
    }
}

/// Un profil nommé de `profils.json`, au format de la 0.30.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ProfilNomme {
    pub name: String,
    pub state: String,
    pub at: String,
    pub gpu_uuid: String,
    pub gpu_name: String,
    pub driver_version: String,
    pub note: String,
}

impl ProfilNomme {
    /// Par identifiant quand les deux en ont un, par nom sinon.
    #[must_use]
    pub fn va_avec(&self, carte: &Identite) -> bool {
        if !self.gpu_uuid.is_empty() && !carte.uuid.is_empty() {
            self.gpu_uuid.eq_ignore_ascii_case(&carte.uuid)
        } else {
            self.gpu_name.eq_ignore_ascii_case(&carte.nom)
        }
    }

    fn s_appelle(&self, nom: &str) -> bool {
        self.name.trim().to_lowercase() == nom.trim().to_lowercase()
    }
}

/// La liste sans le profil de ce nom pour cette carte.
#[must_use]
pub fn sans_le_profil(mut profils: Vec<ProfilNomme>, nom: &str, carte: &Identite) -> Vec<ProfilNomme> {
    profils.retain(|p| !(p.va_avec(carte) && p.s_appelle(nom)));
    profils
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn limites() -> Limites {
        Limites {
            puissance_min_mw: 150_000,
            puissance_max_mw: 400_000,
            puissance_usine_mw: 320_000,
            frequence_min: 210,
            frequence_max: 3105,
            coeur_min: -1000,
            coeur_max: 1000,
            memoire_min: -2000,
            memoire_max: 6000,
            plafond_possible: true,
            puissance_reglable: true,
        }
    }

    #[test]
    fn la_forme_gardee_fait_l_aller_retour_et_refuse_le_reste() {
        let etat = EtatGpu {
            puissance_mw: 272_000,
            plafond_mhz: 2550,
            decalage_coeur: 150,
            decalage_memoire: -200,
            au_demarrage: true,
        };
        assert_eq!(etat.brut(), "p=272000;c=2550;o=150;m=-200;b=1");
        assert_eq!(EtatGpu::depuis_brut(&etat.brut()), Some(etat));
        for faux in ["", "illisible", "c=2550", "p=0", "p=1;o=x", "p=1;z=2", "p=-5"] {
            assert_eq!(EtatGpu::depuis_brut(faux), None, "{faux}");
        }
        assert_eq!(
            etat.decrire(),
            "272 W · plafond 2550 MHz · GPU +150 MHz · mémoire -200 MHz · au démarrage"
        );
    }

    #[test]
    fn la_carte_et_les_bornes_d_aria_refusent_ce_qui_depasse() {
        let carte = limites();
        let prudentes = carte.prudentes();
        let base = carte.usine(0);
        assert_eq!(base.puissance_mw, 320_000);
        assert!(prudentes.permet(&base).is_ok());
        let essai = EtatGpu {
            decalage_coeur: 500,
            ..base
        };
        assert!(carte.permet(&essai).is_ok());
        assert!(prudentes.permet(&essai).is_err());
        for faux in [
            EtatGpu {
                puissance_mw: 100_000,
                ..base
            },
            EtatGpu {
                plafond_mhz: 900,
                ..base
            },
            EtatGpu {
                decalage_memoire: 2000,
                ..base
            },
        ] {
            assert!(prudentes.permet(&faux).is_err(), "{faux:?}");
        }
        let ancienne = Limites {
            plafond_possible: false,
            ..prudentes
        };
        assert!(
            ancienne
                .permet(&EtatGpu {
                    plafond_mhz: 2000,
                    ..base
                })
                .is_err()
        );
    }

    #[test]
    fn une_puissance_verrouillee_ne_compte_pas_dans_les_plages() {
        // Portable : la limite en vigueur (40 W en mode équilibré) change avec le mode du fabricant.
        let portable = Limites {
            puissance_min_mw: 40_000,
            puissance_max_mw: 40_000,
            puissance_usine_mw: 40_000,
            puissance_reglable: false,
            ..limites()
        };
        let garde = EtatGpu {
            puissance_mw: 80_000,
            decalage_coeur: 100,
            ..portable.usine(0)
        };
        assert!(portable.permet(&garde).is_ok());
        assert!(
            portable
                .permet(&EtatGpu {
                    decalage_coeur: 5000,
                    ..garde
                })
                .is_err()
        );
        assert!(
            limites()
                .permet(&EtatGpu {
                    puissance_mw: 80_000,
                    ..garde
                })
                .is_err()
        );
    }

    #[test]
    fn un_essai_non_garde_est_oublie_apres_un_redemarrage() {
        let demarrage = datetime!(2026-12-10 08:00:00 +01:00);
        let pose = |brut: &str, le: &str| ReglagePose {
            current: brut.to_owned(),
            applied_at: le.to_owned(),
            ..ReglagePose::default()
        };
        let avant = "2026-12-09T23:00:00.1234567+01:00";
        assert!(pose("p=272000;c=2550;b=0", avant).efface_par_redemarrage(demarrage));
        assert!(!pose("p=272000;c=2550;b=1", avant).efface_par_redemarrage(demarrage));
        assert!(!pose("p=272000;b=0", "2026-12-10T08:05:00+01:00").efface_par_redemarrage(demarrage));
        assert!(!pose("illisible", avant).efface_par_redemarrage(demarrage));
    }

    #[test]
    fn un_profil_suit_sa_carte_et_se_remplace_par_son_nom() {
        let carte = Identite {
            nom: "RTX 4080 SUPER".to_owned(),
            uuid: "GPU-1".to_owned(),
            ..Identite::default()
        };
        let profil = |nom: &str, uuid: &str| ProfilNomme {
            name: nom.to_owned(),
            gpu_uuid: uuid.to_owned(),
            ..ProfilNomme::default()
        };
        let reste = sans_le_profil(
            vec![
                profil("Calme", "gpu-1"),
                profil("Calme", "GPU-2"),
                profil("Vif", "GPU-1"),
            ],
            " calme ",
            &carte,
        );
        assert_eq!(reste.len(), 2);
        assert!(profil("x", "GPU-2").va_avec(&Identite {
            uuid: "GPU-2".to_owned(),
            ..carte
        }));
    }
}
