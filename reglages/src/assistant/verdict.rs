//! L'avis d'Aria à la fin de Performance : le gain sur le réglage d'Équilibre vaut-il les watts et les degrés en plus ?
//! Compare deux mesures, sans rien lire ni modifier.

use serde::Serialize;

use super::mesure::Statistiques;

/// En dessous, le gain ne se sent pas en jeu.
const PETIT_GAIN: f64 = 3.0;
/// À partir de là, le gain est net.
const GAIN_NET: f64 = 8.0;
/// Au-delà, chaque image gagnée coûte trop de watts.
const WATTS_PAR_IMAGE_MAX: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Genre {
    Inconnu,
    NeVautPasLeCoup,
    Cher,
    VautLeCoup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Avis {
    pub genre: Genre,
    pub titre: String,
    pub details: Vec<String>,
}

/// Un nombre à la française, avec ses décimales utiles.
fn nombre(valeur: f64, decimales: usize) -> String {
    let texte = format!("{valeur:.decimales$}");
    let texte = if texte.contains('.') && decimales == 1 {
        texte.trim_end_matches(".0")
    } else {
        &texte
    };
    texte.replace('.', ",")
}

/// « +12 », « -3 », « 0 ».
fn signe(valeur: f64) -> String {
    let rond = valeur.round();
    if rond > 0.0 {
        format!("+{rond:.0}")
    } else if rond < 0.0 {
        format!("{rond:.0}")
    } else {
        "0".to_owned()
    }
}

/// `images` et `images_equilibre` sont les FPS moyens du banc à la même définition ; sans eux, la fréquence sert
/// d'indice. `equilibre` manque quand le résultat enregistré n'a pas ses mesures.
#[must_use]
pub fn juger(
    performance: &Statistiques,
    images: Option<f64>,
    equilibre: Option<&Statistiques>,
    images_equilibre: Option<f64>,
) -> Avis {
    let avis = |genre, titre: &str, details| Avis {
        genre,
        titre: titre.to_owned(),
        details,
    };
    let Some(equilibre) = equilibre else {
        return avis(
            Genre::Inconnu,
            "Comparaison avec Équilibre impossible",
            vec![
                "Le résultat d'Équilibre enregistré ne contient pas ses mesures : refais Équilibre, ou sa validation de \
                 15 minutes, puis relance Performance pour obtenir l'avis."
                    .to_owned(),
            ],
        );
    };
    let watts = performance
        .puissance_moyenne
        .zip(equilibre.puissance_moyenne)
        .map(|(a, b)| a - b);
    let watts_pour_cent = watts
        .zip(equilibre.puissance_moyenne.filter(|p| *p > 0.0))
        .map(|(w, base)| w / base * 100.0);
    let mut details = Vec::new();
    let (nul, net) = match images.zip(images_equilibre.filter(|f| *f > 0.0)) {
        Some((apres, avant)) => {
            let gagnees = apres - avant;
            let gain = gagnees / avant * 100.0;
            details.push(format!(
                "{} FPS ({} %) par rapport à Équilibre.",
                signe(gagnees),
                signe(gain)
            ));
            let cout = watts.filter(|_| gagnees > 0.0).map(|w| w / gagnees);
            if let Some(c) = cout {
                details.push(format!(
                    "Coût : {} W par FPS gagné (au-delà de {} W, c'est cher payé).",
                    nombre(c, 1),
                    nombre(WATTS_PAR_IMAGE_MAX, 1)
                ));
            }
            if let (Some(a), Some(b)) = (
                performance.puissance_moyenne.filter(|p| *p > 0.0),
                equilibre.puissance_moyenne.filter(|p| *p > 0.0),
            ) {
                details.push(format!(
                    "Efficacité : {} FPS/W, contre {} FPS/W avec Équilibre.",
                    nombre(apres / a, 2),
                    nombre(avant / b, 2)
                ));
            }
            let trop_cher = cout.is_some_and(|c| c > WATTS_PAR_IMAGE_MAX);
            (gain < PETIT_GAIN || trop_cher, gain >= GAIN_NET && !trop_cher)
        }
        None => {
            // Sans FPS mesurés : les images montent en général moins vite que la fréquence.
            let gain = if equilibre.frequence_moyenne > 0.0 {
                (performance.frequence_moyenne - equilibre.frequence_moyenne) / equilibre.frequence_moyenne
                    * 100.0
            } else {
                0.0
            };
            details.push(format!(
                "Fréquence {} % par rapport à Équilibre (estimation sans FPS mesurés : les FPS montent en général moins \
                 que la fréquence).",
                signe(gain)
            ));
            (
                gain < PETIT_GAIN || watts_pour_cent.is_some_and(|w| w > gain),
                gain >= GAIN_NET && !watts_pour_cent.is_some_and(|w| w > 0.0),
            )
        }
    };
    let chaleur = format!(
        "{} °C",
        signe(f64::from(performance.temperature_max) - f64::from(equilibre.temperature_max))
    );
    let consommation = watts.zip(watts_pour_cent).map_or_else(
        || format!("Température max {chaleur}."),
        |(w, p)| {
            format!(
                "Consommation {} W ({} %), température max {chaleur}.",
                signe(w),
                signe(p)
            )
        },
    );
    details.insert(1.min(details.len()), consommation);
    if nul {
        avis(
            Genre::NeVautPasLeCoup,
            "Ne vaut pas le coup : Équilibre recommandé",
            details,
        )
    } else if net {
        avis(
            Genre::VautLeCoup,
            "Vaut le coup : gain net pour un coût raisonnable",
            details,
        )
    } else {
        avis(
            Genre::Cher,
            "Gain réel mais cher : à réserver aux jeux qui en ont besoin",
            details,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesure(watts: f64, frequence: f64, temperature: u32) -> Statistiques {
        Statistiques {
            puissance_moyenne: Some(watts),
            frequence_moyenne: frequence,
            temperature_max: temperature,
            ..Statistiques::default()
        }
    }

    #[test]
    fn un_petit_gain_ou_un_gain_trop_cher_renvoie_a_equilibre() {
        let equilibre = mesure(250.0, 2550.0, 65);
        let petit = juger(
            &mesure(300.0, 2600.0, 70),
            Some(102.0),
            Some(&equilibre),
            Some(100.0),
        );
        assert_eq!(petit.genre, Genre::NeVautPasLeCoup);
        let cher = juger(
            &mesure(360.0, 2800.0, 75),
            Some(110.0),
            Some(&equilibre),
            Some(100.0),
        );
        assert_eq!(cher.genre, Genre::NeVautPasLeCoup);
        assert_eq!(
            cher.details[1],
            "Consommation +110 W (+44 %), température max +10 °C."
        );
        assert!(cher.details.iter().any(|d| d.starts_with("Coût : 11 W")));
    }

    #[test]
    fn un_gain_net_et_peu_couteux_vaut_le_coup_un_gain_moyen_est_cher() {
        let equilibre = mesure(250.0, 2550.0, 65);
        let net = juger(
            &mesure(270.0, 2800.0, 66),
            Some(110.0),
            Some(&equilibre),
            Some(100.0),
        );
        assert_eq!(net.genre, Genre::VautLeCoup);
        assert_eq!(net.details[0], "+10 FPS (+10 %) par rapport à Équilibre.");
        let moyen = juger(
            &mesure(262.0, 2650.0, 66),
            Some(105.0),
            Some(&equilibre),
            Some(100.0),
        );
        assert_eq!(moyen.genre, Genre::Cher);
        assert!(
            moyen
                .details
                .contains(&"Efficacité : 0,40 FPS/W, contre 0,40 FPS/W avec Équilibre.".to_owned())
        );
    }

    #[test]
    fn sans_images_la_frequence_juge_et_sans_equilibre_rien_n_est_dit() {
        let equilibre = mesure(250.0, 2500.0, 65);
        assert_eq!(
            juger(&mesure(300.0, 2550.0, 70), None, Some(&equilibre), None).genre,
            Genre::NeVautPasLeCoup
        );
        assert_eq!(
            juger(&mesure(245.0, 2750.0, 64), None, Some(&equilibre), None).genre,
            Genre::VautLeCoup
        );
        assert_eq!(juger(&equilibre, None, None, None).genre, Genre::Inconnu);
    }
}
