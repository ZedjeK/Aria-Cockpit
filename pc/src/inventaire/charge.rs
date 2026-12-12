//! La lecture de la limite de charge dans les espaces WMI que Dell et HP ajoutent à leurs portables.

use super::wmi;
use crate::charge::{DELL_ARRET, DELL_MODE, DELL_REPRISE, Fabricant, LimiteDeCharge, ModeDell};

const DELL_ATTRIBUTS: &str = r"root\dcim\sysman\biosattributes";
const DELL_SECURITE: &str = r"root\dcim\sysman\wmisecurity";
const HP: &str = r"root\HP\InstrumentedBIOS";

/// La valeur actuelle d'un attribut Dell ; les noms demandés sont des constantes.
fn dell(classe: &str, nom: &str) -> Option<String> {
    wmi::lire(
        DELL_ATTRIBUTS,
        &format!("SELECT AttributeName, CurrentValue FROM {classe}"),
    )
    .ok()?
    .iter()
    .find(|l| l.texte("AttributeName") == nom)
    .map(|l| l.premier_texte("CurrentValue"))
    .filter(|v| !v.is_empty())
}

pub(crate) fn lire(fabricant: Fabricant) -> Option<LimiteDeCharge> {
    match fabricant {
        Fabricant::Dell => {
            let seuil = |nom| {
                dell("IntegerAttribute", nom)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0)
            };
            let mode = ModeDell {
                mode: dell("EnumerationAttribute", DELL_MODE)?,
                reprise: seuil(DELL_REPRISE),
                arret: seuil(DELL_ARRET),
            };
            let mot_de_passe = wmi::lire(DELL_SECURITE, "SELECT NameId, IsPasswordSet FROM PasswordObject")
                .is_ok_and(|lignes| {
                    lignes.iter().any(|l| {
                        l.texte("NameId").eq_ignore_ascii_case("Admin")
                            && l.entier("IsPasswordSet") == Some(1)
                    })
                });
            Some(LimiteDeCharge::chez_dell(mode, mot_de_passe))
        }
        Fabricant::Hp => {
            let reglage = wmi::lire(
                HP,
                "SELECT Name, CurrentValue, PossibleValues FROM HP_BIOSEnumeration WHERE Name = 'Battery Health Manager'",
            )
            .ok()?
            .into_iter()
            .find(|l| !l.texte("CurrentValue").is_empty())?;
            let mot_de_passe = wmi::lire(
                HP,
                "SELECT Name, IsSet FROM HP_BIOSPassword WHERE Name = 'Setup Password'",
            )
            .is_ok_and(|lignes| lignes.iter().any(|l| l.entier("IsSet") == Some(1)));
            Some(LimiteDeCharge::chez_hp(
                &reglage.texte("CurrentValue"),
                &reglage.textes("PossibleValues"),
                mot_de_passe,
            ))
        }
    }
}
