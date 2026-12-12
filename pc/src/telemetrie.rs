//! Les mesures en direct de la carte graphique, mises en forme.

use serde::Serialize;

/// À partir de cette température, la carte peut baisser sa fréquence.
const CHAUD: u32 = 83;

/// Une mesure à montrer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesure {
    pub cle: &'static str,
    pub libelle: &'static str,
    pub valeur: String,
    pub unite: &'static str,
    pub detail: String,
    /// Part du maximum, de 0 à 1.
    pub part: f64,
    pub chaud: bool,
}

/// Un instant de la carte ; `None` pour ce qu'elle ne dit pas.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Releve {
    pub temperature: Option<u32>,
    pub charge: Option<u32>,
    pub memoire_utilisee: Option<u64>,
    pub memoire_totale: Option<u64>,
    pub frequence: Option<u32>,
    pub frequence_max: Option<u32>,
    pub puissance_mw: Option<u32>,
    pub limite_mw: Option<u32>,
    pub ventilateur: Option<u32>,
}

fn part(valeur: f64, maximum: f64) -> f64 {
    if maximum > 0.0 {
        (valeur / maximum).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn gio(octets: u64) -> String {
    format!("{:.1}", octets as f64 / f64::from(1_u32 << 30)).replace('.', ",")
}

/// Les mesures que la carte donne, dans l'ordre de la page.
#[must_use]
pub fn decrire(i: &Releve) -> Vec<Mesure> {
    let mesure = |cle, libelle, valeur: String, unite, detail: String, part| Mesure {
        cle,
        libelle,
        valeur,
        unite,
        detail,
        part,
        chaud: false,
    };
    let mut mesures = Vec::new();
    if let Some(t) = i.temperature {
        let chaud = t >= CHAUD;
        let detail = if chaud {
            "Chaude : baisse de fréquence possible"
        } else {
            "Cœur du GPU"
        };
        mesures.push(Mesure {
            chaud,
            ..mesure(
                "temp",
                "Température",
                t.to_string(),
                "°C",
                detail.to_owned(),
                part(t.into(), 100.0),
            )
        });
    }
    if let Some(c) = i.charge {
        mesures.push(mesure(
            "charge",
            "Charge GPU",
            c.to_string(),
            "%",
            "Utilisation du processeur graphique".to_owned(),
            part(c.into(), 100.0),
        ));
    }
    if let (Some(utilisee), Some(totale)) = (i.memoire_utilisee, i.memoire_totale)
        && totale > 0
    {
        mesures.push(mesure(
            "memoire",
            "Mémoire vidéo",
            gio(utilisee),
            "Go",
            format!("sur {} Go", gio(totale)),
            part(utilisee as f64, totale as f64),
        ));
    }
    if let Some(f) = i.frequence {
        let detail = i
            .frequence_max
            .map_or_else(|| "Cœur graphique".to_owned(), |m| format!("max {m} MHz"));
        let maximum = i.frequence_max.map_or(0.0, f64::from);
        mesures.push(mesure(
            "frequence",
            "Fréquence",
            f.to_string(),
            "MHz",
            detail,
            part(f.into(), maximum),
        ));
    }
    if let Some(p) = i.puissance_mw {
        let watts = f64::from(p) / 1000.0;
        let limite = i.limite_mw.map(|l| f64::from(l) / 1000.0);
        let detail = limite.map_or_else(|| "Carte graphique".to_owned(), |l| format!("limite {l:.0} W"));
        mesures.push(mesure(
            "puissance",
            "Consommation",
            format!("{watts:.0}"),
            "W",
            detail,
            part(watts, limite.unwrap_or(0.0)),
        ));
    }
    if let Some(v) = i.ventilateur {
        let detail = if v == 0 {
            "À l'arrêt (mode silencieux)"
        } else {
            "Vitesse"
        };
        mesures.push(mesure(
            "ventilateur",
            "Ventilateur",
            v.to_string(),
            "%",
            detail.to_owned(),
            part(v.into(), 100.0),
        ));
    }
    mesures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_mesures_se_mettent_en_forme() {
        let mesures = decrire(&Releve {
            temperature: Some(85),
            memoire_utilisee: Some(3 << 29),
            memoire_totale: Some(16 << 30),
            puissance_mw: Some(142_400),
            limite_mw: Some(320_000),
            ventilateur: Some(0),
            ..Releve::default()
        });
        let cles: Vec<_> = mesures.iter().map(|m| m.cle).collect();
        assert_eq!(cles, ["temp", "memoire", "puissance", "ventilateur"]);
        assert!(mesures[0].chaud);
        assert_eq!(mesures[1].valeur, "1,5");
        assert_eq!(mesures[1].detail, "sur 16,0 Go");
        assert_eq!(
            (mesures[2].valeur.as_str(), mesures[2].detail.as_str()),
            ("142", "limite 320 W")
        );
        assert!(mesures[3].detail.contains("silencieux"));
    }

    #[test]
    fn une_carte_muette_ne_donne_rien() {
        assert!(decrire(&Releve::default()).is_empty());
    }
}
