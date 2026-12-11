//! Le garde-fou : les plantages du pilote NVIDIA notés dans le journal de Windows, regroupés et commentés. Lecture
//! seule.

use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::reglage_gpu::EtatGpu;

/// Des événements à moins de dix secondes l'un de l'autre sont un seul incident.
const FENETRE: Duration = Duration::seconds(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evenement {
    pub le: OffsetDateTime,
    pub source: String,
    pub identifiant: u32,
    pub donnees: String,
}

/// Du moins parlant au plus grave : un incident prend le genre le plus grave de ses événements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Genre {
    ErreurDuPilote,
    ExceptionDeCalcul,
    AccesMemoire,
    PiloteRelance,
}

impl Genre {
    #[must_use]
    pub fn de(evenement: &Evenement) -> Self {
        let donnees = evenement.donnees.to_ascii_lowercase();
        match (evenement.source.as_str(), evenement.identifiant) {
            ("Display", 4101) => Self::PiloteRelance,
            ("nvlddmkm", 13) if donnees.contains("out of range address") || donnees.contains("illegal") => {
                Self::AccesMemoire
            }
            ("nvlddmkm", 13) => Self::ExceptionDeCalcul,
            _ => Self::ErreurDuPilote,
        }
    }

    #[must_use]
    pub fn decrire(self) -> &'static str {
        match self {
            Self::PiloteRelance => "pilote relancé par Windows",
            Self::AccesMemoire => "accès mémoire invalide",
            Self::ExceptionDeCalcul => "exception d'un calcul sur la carte",
            Self::ErreurDuPilote => "erreur du pilote",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incident {
    pub le: OffsetDateTime,
    pub genre: Genre,
    pub evenements: usize,
    /// Les lignes du journal de Windows qui le composent, de la plus ancienne à la plus récente.
    pub lignes: Vec<Evenement>,
}

/// Les incidents, du plus ancien au plus récent.
#[must_use]
pub fn grouper(mut evenements: Vec<Evenement>) -> Vec<Incident> {
    evenements.sort_by_key(|e| e.le);
    let mut incidents: Vec<Incident> = Vec::new();
    let mut dernier = None;
    for evenement in &evenements {
        let genre = Genre::de(evenement);
        let meme = dernier.is_some_and(|d| evenement.le - d <= FENETRE);
        match incidents.last_mut().filter(|_| meme) {
            Some(incident) => {
                incident.genre = incident.genre.max(genre);
                incident.evenements += 1;
                incident.lignes.push(evenement.clone());
            }
            None => incidents.push(Incident {
                le: evenement.le,
                genre,
                evenements: 1,
                lignes: vec![evenement.clone()],
            }),
        }
        dernier = Some(evenement.le);
    }
    incidents
}

/// La clé d'un incident : l'heure de sa première ligne, à la seconde (« 2026-12-10T21:30:05 »).
#[must_use]
pub fn cle(le: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        le.year(),
        u8::from(le.month()),
        le.day(),
        le.hour(),
        le.minute(),
        le.second()
    )
}

/// « 10/12 à 21:30 », à l'heure du PC.
#[must_use]
pub fn quand(le: OffsetDateTime) -> String {
    format!(
        "{:02}/{:02} à {:02}:{:02}",
        le.day(),
        u8::from(le.month()),
        le.hour(),
        le.minute()
    )
}

/// Ce que valent les incidents survenus depuis le réglage posé.
#[must_use]
pub fn conseil(incidents: &[Incident], pose_le: OffsetDateTime, actuel: &EtatGpu) -> Option<String> {
    let depuis: Vec<&Incident> = incidents.iter().filter(|i| i.le >= pose_le).collect();
    let dernier = depuis.last()?;
    let mut genres: Vec<Genre> = depuis.iter().map(|i| i.genre).collect();
    genres.sort_by(|a, b| b.cmp(a));
    genres.dedup();
    let detail: Vec<String> = genres
        .iter()
        .map(|g| {
            format!(
                "{} × {}",
                depuis.iter().filter(|i| i.genre == *g).count(),
                g.decrire()
            )
        })
        .collect();
    let debut = format!(
        "{} incident{} du pilote NVIDIA depuis le réglage du {} ({}), le dernier le {}. ",
        depuis.len(),
        if depuis.len() > 1 { "s" } else { "" },
        quand(pose_le),
        detail.join(", "),
        quand(dernier.le)
    );
    if depuis.iter().all(|i| i.genre == Genre::ErreurDuPilote) {
        return Some(
            debut
                + "Des erreurs isolées du pilote existent aussi sans aucun réglage : si elles se répètent en \
                             jeu, reviens au réglage d'origine pour comparer.",
        );
    }
    let cause = if depuis.iter().any(|i| i.genre == Genre::AccesMemoire) {
        "Un accès mémoire invalide vient le plus souvent d'un cœur graphique qui calcule faux (décalage ou undervolt \
         trop poussé), plus rarement de la mémoire. "
    } else {
        "Ce réglage est probablement instable, au moins sous un calcul intensif. "
    };
    let essai = if actuel.decalage_memoire > 0 {
        "un calcul vérifié à pleine puissance et un test de la mémoire vidéo"
    } else {
        "un calcul vérifié à pleine puissance"
    };
    Some(format!(
        "{debut}{cause}Reviens au réglage d'origine, puis revalide avec {essai}."
    ))
}

/// Les événements de la sortie XML de `wevtutil` (une suite de `<Event>` sans racine).
#[must_use]
pub fn lire_xml(xml: &str) -> Vec<Evenement> {
    let entier = format!("<r>{}</r>", xml.trim_start_matches('\u{feff}'));
    let Ok(document) = roxmltree::Document::parse(&entier) else {
        return Vec::new();
    };
    document
        .descendants()
        .filter(|n| n.tag_name().name() == "Event")
        .filter_map(|evenement| {
            let systeme = |nom: &str| evenement.descendants().find(|n| n.tag_name().name() == nom);
            let le = systeme("TimeCreated")?.attribute("SystemTime")?;
            let le = OffsetDateTime::parse(le, &Rfc3339).ok()?;
            Some(Evenement {
                le,
                source: systeme("Provider")?.attribute("Name")?.to_owned(),
                identifiant: systeme("EventID")?.text()?.trim().parse().ok()?,
                donnees: evenement
                    .descendants()
                    .filter(|n| n.tag_name().name() == "Data")
                    .filter_map(|n| n.text())
                    .collect::<Vec<_>>()
                    .join(" | "),
            })
        })
        .collect()
}

/// Les incidents des `jours` derniers jours, à l'heure du PC ; vide si le journal ne se lit pas.
#[cfg(windows)]
#[must_use]
pub fn lire(jours: u32) -> Vec<Incident> {
    use std::os::windows::process::CommandExt;

    let Some(system32) = crate::inventaire::system32() else {
        return Vec::new();
    };
    let requete = format!(
        "/q:*[System[((Provider[@Name='Display'] and EventID=4101) or (Provider[@Name='nvlddmkm'] and (Level=1 or \
         Level=2))) and TimeCreated[timediff(@SystemTime) <= {}]]]",
        u64::from(jours) * 86_400_000
    );
    let sortie = std::process::Command::new(system32.join("wevtutil.exe"))
        .args(["qe", "System", &requete, "/f:xml", "/c:500", "/rd:true"])
        // L'appli est élevée : un environnement que l'utilisateur ne peut pas avoir préparé.
        .env_clear()
        .env("SystemRoot", system32.parent().unwrap_or(&system32))
        // Aucune fenêtre de console.
        .creation_flags(0x0800_0000)
        .output();
    let Ok(sortie) = sortie else {
        return Vec::new();
    };
    let decalage = crate::diagnostic::maintenant().offset();
    let mut evenements = lire_xml(&String::from_utf8_lossy(&sortie.stdout));
    for evenement in &mut evenements {
        evenement.le = evenement.le.to_offset(decalage);
    }
    grouper(evenements)
}

/// La forme montrée à la page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncidentVu {
    pub cle: String,
    pub quand: String,
    pub genre: &'static str,
    pub evenements: usize,
    /// Le réglage d'Aria en place à ce moment-là, d'après son journal.
    pub reglage: Option<String>,
    /// Ce que la personne faisait, noté par elle.
    pub note: String,
}

impl From<&Incident> for IncidentVu {
    fn from(incident: &Incident) -> Self {
        Self {
            cle: cle(incident.le),
            quand: quand(incident.le),
            genre: incident.genre.decrire(),
            evenements: incident.evenements,
            reglage: None,
            note: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn evenement(seconde: i64, source: &str, identifiant: u32, donnees: &str) -> Evenement {
        Evenement {
            le: datetime!(2026-12-10 21:00:00 +01:00) + Duration::seconds(seconde),
            source: source.to_owned(),
            identifiant,
            donnees: donnees.to_owned(),
        }
    }

    #[test]
    fn les_evenements_proches_font_un_incident_au_genre_le_plus_grave() {
        let incidents = grouper(vec![
            evenement(100, "nvlddmkm", 153, ""),
            evenement(0, "nvlddmkm", 13, "Graphics Exception"),
            evenement(5, "Display", 4101, ""),
            evenement(14, "nvlddmkm", 13, "Illegal memory"),
        ]);
        assert_eq!(incidents.len(), 2);
        assert_eq!(
            (incidents[0].genre, incidents[0].evenements),
            (Genre::PiloteRelance, 3)
        );
        assert_eq!(incidents[1].genre, Genre::ErreurDuPilote);
    }

    #[test]
    fn le_conseil_ne_compte_que_depuis_le_reglage() {
        let incidents = grouper(vec![
            evenement(-500, "Display", 4101, ""),
            evenement(60, "nvlddmkm", 13, "Out Of Range Address"),
        ]);
        let pose = datetime!(2026-12-10 21:00:00 +01:00);
        let texte = conseil(&incidents, pose, &EtatGpu::default()).unwrap();
        assert!(texte.starts_with(
            "1 incident du pilote NVIDIA depuis le réglage du 10/12 à 21:00 (1 × accès mémoire"
        ));
        assert!(conseil(&incidents, pose + Duration::hours(1), &EtatGpu::default()).is_none());
    }

    #[test]
    fn la_sortie_de_wevtutil_se_lit() {
        let xml = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System>\
                   <Provider Name='nvlddmkm'/><EventID Qualifiers='0'>13</EventID>\
                   <TimeCreated SystemTime='2026-12-10T20:00:00.1234567Z'/></System>\
                   <EventData><Data>\\Device\\Video3</Data><Data>Illegal</Data></EventData></Event>";
        let lus = lire_xml(&format!("{xml}\r\n{xml}"));
        assert_eq!(lus.len(), 2);
        assert_eq!(
            (lus[0].identifiant, Genre::de(&lus[0])),
            (13, Genre::AccesMemoire)
        );
        assert!(lire_xml("pas du XML <").is_empty());
    }
}
