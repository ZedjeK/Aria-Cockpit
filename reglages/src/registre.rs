//! Les réglages qui tiennent dans le registre : une valeur DWORD, plusieurs valeurs de l'utilisateur, ou les options
//! globales de DirectX.

use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::systeme::{Donnee, Issue, Ruche, Systeme};

/// La valeur n'existe pas : Windows applique son défaut.
const ABSENT: &str = "absent";
const PAR_DEFAUT: &str = "Par défaut de Windows";

fn mot(systeme: &dyn Systeme, ruche: Ruche, cle: &str, nom: &str) -> Option<u32> {
    match systeme.lire(ruche, cle, nom) {
        Some(Donnee::Mot(v)) => Some(v),
        _ => None,
    }
}

/// Écrit la valeur, ou l'efface si `brut` dit qu'elle n'existait pas.
fn ecrire_ou_effacer(systeme: &dyn Systeme, ruche: Ruche, cle: &str, nom: &str, brut: &str) -> Issue {
    if brut == ABSENT {
        return systeme.effacer(ruche, cle, nom);
    }
    let valeur = brut.parse().map_err(|_| format!("Valeur inattendue : {brut}"))?;
    systeme.ecrire(ruche, cle, nom, &Donnee::Mot(valeur))
}

/// Un réglage porté par une valeur DWORD.
pub(crate) struct Dword {
    pub(crate) fiche: Fiche,
    pub(crate) ruche: Ruche,
    pub(crate) cle: &'static str,
    pub(crate) nom: &'static str,
    /// Ce que Windows fait quand la valeur manque ; `None` : on la dit absente.
    pub(crate) defaut: Option<u32>,
    pub(crate) voulu: u32,
    pub(crate) motif: &'static str,
    pub(crate) decrire: fn(u32) -> String,
    pub(crate) sans_objet: Option<String>,
}

impl Dword {
    fn valeur(&self, v: u32) -> Valeur {
        Valeur::nouvelle(v.to_string(), (self.decrire)(v))
    }

    #[cfg(test)]
    pub(crate) fn essai(
        id: &str,
        ruche: Ruche,
        cle: &'static str,
        nom: &'static str,
        defaut: Option<u32>,
        voulu: u32,
    ) -> Self {
        Self {
            fiche: Fiche::nouvelle(id, id, Categorie::Windows),
            ruche,
            cle,
            nom,
            defaut,
            voulu,
            motif: "",
            decrire: |v| v.to_string(),
            sans_objet: None,
        }
    }
}

impl Reglage for Dword {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        self.sans_objet.clone()
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(
            match mot(systeme, self.ruche, self.cle, self.nom).or(self.defaut) {
                Some(v) => self.valeur(v),
                None => Valeur::nouvelle(ABSENT, PAR_DEFAUT),
            },
        )
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: self.valeur(self.voulu),
            motif: self.motif.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        if brut == ABSENT {
            return Some(PAR_DEFAUT.to_owned());
        }
        brut.parse().ok().map(self.decrire)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        ecrire_ou_effacer(systeme, self.ruche, self.cle, self.nom, brut)
    }
}

/// Une valeur d'un réglage à plusieurs valeurs : clé, nom, défaut de Windows, valeur voulue.
pub(crate) type Partie = (&'static str, &'static str, u32, u32);

/// Plusieurs valeurs de l'utilisateur qui vont ensemble, sauvegardées dans une chaîne « 1;absent;0 ».
pub(crate) struct Groupe {
    pub(crate) fiche: Fiche,
    pub(crate) parties: &'static [Partie],
    pub(crate) motif: &'static str,
    /// Ce qu'on montre quand tout est à la valeur voulue, et quand rien ne l'est.
    pub(crate) coupe: &'static str,
    pub(crate) actif: &'static str,
}

impl Groupe {
    /// Les valeurs en vigueur : celle écrite, sinon le défaut de Windows.
    fn effectives(&self, brut: &str) -> Vec<u32> {
        let mut morceaux = brut.split(';');
        self.parties
            .iter()
            .map(|(_, _, defaut, _)| morceaux.next().and_then(|m| m.parse().ok()).unwrap_or(*defaut))
            .collect()
    }

    fn recevable(&self, brut: &str) -> bool {
        let morceaux: Vec<&str> = brut.split(';').collect();
        morceaux.len() == self.parties.len()
            && morceaux.iter().all(|m| *m == ABSENT || m.parse::<u32>().is_ok())
    }

    fn texte(&self, brut: &str) -> String {
        let coupees = self
            .effectives(brut)
            .iter()
            .zip(self.parties)
            .filter(|(valeur, (_, _, _, voulu))| *valeur == voulu)
            .count();
        if coupees == self.parties.len() {
            self.coupe.to_owned()
        } else if coupees == 0 {
            self.actif.to_owned()
        } else {
            format!(
                "En partie ({coupees}/{} {})",
                self.parties.len(),
                self.coupe.to_lowercase()
            )
        }
    }
}

impl Reglage for Groupe {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let brut = self
            .parties
            .iter()
            .map(|(cle, nom, _, _)| {
                mot(systeme, Ruche::Utilisateur, cle, nom)
                    .map_or_else(|| ABSENT.to_owned(), |v| v.to_string())
            })
            .collect::<Vec<_>>()
            .join(";");
        let affiche = self.texte(&brut);
        Ok(Valeur::nouvelle(brut, affiche))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        let brut = self
            .parties
            .iter()
            .map(|(_, _, _, voulu)| voulu.to_string())
            .collect::<Vec<_>>()
            .join(";");
        let affiche = self.texte(&brut);
        Ok(Cible {
            valeur: Valeur::nouvelle(brut, affiche),
            motif: self.motif.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        self.recevable(brut).then(|| self.texte(brut))
    }

    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        self.effectives(actuelle) == self.effectives(cible)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        if !self.recevable(brut) {
            return Err(format!("Valeur inattendue : {brut}"));
        }
        for ((cle, nom, _, _), morceau) in self.parties.iter().zip(brut.split(';')) {
            ecrire_ou_effacer(systeme, Ruche::Utilisateur, cle, nom, morceau)?;
        }
        Ok(())
    }
}

const DIRECTX: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const OPTIONS_DIRECTX: &str = "DirectXUserGlobalSettings";

/// Une option des réglages globaux de DirectX, rangés dans une seule chaîne « Nom=1;Autre=0; ».
pub(crate) struct OptionDirectx {
    pub(crate) fiche: Fiche,
    pub(crate) option: &'static str,
    pub(crate) motif: &'static str,
}

fn options(systeme: &dyn Systeme) -> Vec<(String, String)> {
    let Some(Donnee::Texte(brut)) = systeme.lire(Ruche::Utilisateur, DIRECTX, OPTIONS_DIRECTX) else {
        return Vec::new();
    };
    brut.split(';')
        .filter_map(|p| p.trim().split_once('='))
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .collect()
}

fn texte_option(brut: &str) -> &'static str {
    match brut {
        "1" => "Activé",
        ABSENT => PAR_DEFAUT,
        _ => "Désactivé",
    }
}

impl Reglage for OptionDirectx {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let brut = options(systeme)
            .into_iter()
            .rev()
            .find(|(n, _)| n.eq_ignore_ascii_case(self.option))
            .map_or_else(|| ABSENT.to_owned(), |(_, v)| v);
        let affiche = texte_option(&brut);
        Ok(Valeur::nouvelle(brut, affiche))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: Valeur::nouvelle("1", texte_option("1")),
            motif: self.motif.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        // Des chiffres seulement : la chaîne porte d'autres options, rien ne doit s'y glisser.
        let chiffres = !brut.is_empty() && brut.len() <= 4 && brut.bytes().all(|c| c.is_ascii_digit());
        (brut == ABSENT || chiffres).then(|| texte_option(brut).to_owned())
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        if self.decrire(brut).is_none() {
            return Err(format!("Valeur inattendue : {brut}"));
        }
        let mut toutes = options(systeme);
        toutes.retain(|(n, _)| !n.eq_ignore_ascii_case(self.option));
        if brut != ABSENT {
            toutes.push((self.option.to_owned(), brut.to_owned()));
        }
        if toutes.is_empty() {
            return systeme.effacer(Ruche::Utilisateur, DIRECTX, OPTIONS_DIRECTX);
        }
        let texte: String = toutes.iter().map(|(n, v)| format!("{n}={v};")).collect();
        systeme.ecrire(
            Ruche::Utilisateur,
            DIRECTX,
            OPTIONS_DIRECTX,
            &Donnee::Texte(texte),
        )
    }
}

/// Une fiche de la catégorie Windows.
pub(crate) fn fiche_windows(id: &str, nom: &str) -> Fiche {
    Fiche::nouvelle(id, nom, Categorie::Windows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faux::Faux;

    const PARTIES: &[Partie] = &[("A", "Un", 1, 0), ("B", "Deux", 0, 1)];

    fn groupe() -> Groupe {
        Groupe {
            fiche: Fiche::nouvelle("g", "g", Categorie::Confidentialite),
            parties: PARTIES,
            motif: "",
            coupe: "Désactivées",
            actif: "Activées",
        }
    }

    #[test]
    fn un_groupe_lit_le_defaut_de_windows_et_remet_l_absence() {
        let (faux, g) = (Faux::default(), groupe());
        let avant = g.lire(&faux).unwrap();
        assert_eq!(avant, Valeur::nouvelle("absent;absent", "Activées"));
        g.appliquer(&faux, "0;1").unwrap();
        assert_eq!(g.lire(&faux).unwrap().affiche, "Désactivées");
        g.appliquer(&faux, "0;absent").unwrap();
        assert_eq!(g.lire(&faux).unwrap().affiche, "En partie (1/2 désactivées)");
        g.appliquer(&faux, &avant.brut).unwrap();
        assert_eq!(faux.valeur(Ruche::Utilisateur, "A", "Un"), None);
        for faux_brut in ["0", "0;1;1", "0;x", ""] {
            assert!(g.decrire(faux_brut).is_none(), "{faux_brut}");
            assert!(g.appliquer(&faux, faux_brut).is_err(), "{faux_brut}");
        }
        // « absent » vaut le défaut : la cible est atteinte si Windows fait déjà ce qu'on veut.
        assert!(g.atteint("0;1", "0;1") && !g.atteint("absent;1", "0;1"));
    }

    #[test]
    fn une_option_directx_ne_touche_pas_aux_autres() {
        let faux = Faux::default();
        faux.poser(
            Ruche::Utilisateur,
            DIRECTX,
            OPTIONS_DIRECTX,
            Donnee::Texte("VRROptimizeEnable=0;SwapEffectUpgradeEnable=0;".to_owned()),
        );
        let option = OptionDirectx {
            fiche: fiche_windows("v", "v"),
            option: "VRROptimizeEnable",
            motif: "",
        };
        option.appliquer(&faux, "1").unwrap();
        assert_eq!(
            faux.valeur(Ruche::Utilisateur, DIRECTX, OPTIONS_DIRECTX),
            Some(Donnee::Texte(
                "SwapEffectUpgradeEnable=0;VRROptimizeEnable=1;".to_owned()
            ))
        );
        assert!(option.appliquer(&faux, "1;Autre=1").is_err());
        option.appliquer(&faux, ABSENT).unwrap();
        assert_eq!(option.lire(&faux).unwrap().brut, ABSENT);
    }
}
