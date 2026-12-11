//! Le rapport d'incidents du pilote graphique, en Markdown, fait pour être collé dans une IA ou envoyé à quelqu'un : la
//! carte, le réglage en place, l'historique des réglages, et chaque incident avec ses lignes brutes, le réglage qui
//! était en place à ce moment-là et ce que la personne faisait. Rien d'identifiant : ni nom du PC, ni utilisateur, ni
//! numéro de carte. Ce module ne lit rien : tout lui est donné.

use std::collections::BTreeMap;
use std::fmt::Write;

use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, Weekday};

use crate::incidents::{Incident, cle};

/// Les changements de réglage listés au plus : l'assistant en fait des dizaines par passage, seuls les derniers
/// éclairent un incident.
pub const CHANGEMENTS_MAX: usize = 40;

/// Ce qu'il faut pour écrire le rapport.
pub struct Entree<'a> {
    pub genere_le: OffsetDateTime,
    pub version_appli: &'a str,
    pub carte: &'a str,
    pub pilote: &'a str,
    pub windows: &'a str,
    /// Le réglage en place sur la carte, en une phrase.
    pub en_place: Option<&'a str>,
    pub pose_le: Option<OffsetDateTime>,
    /// Les valeurs d'usine, si Aria a réglé la carte.
    pub usine: Option<&'a str>,
    /// Le résultat d'Équilibre, en une phrase.
    pub equilibre: Option<&'a str>,
    /// La courbe de ventilation que l'appli tient, s'il y en a une.
    pub courbe: Option<&'a str>,
    /// Les profils enregistrés : nom et réglage.
    pub profils: &'a [(String, String)],
    /// Les lignes de `gpu-profile.log` (« 2026-10-30 14:06:46 Appliqué : … »), les plus anciennes d'abord.
    pub journal: &'a [String],
    pub incidents: &'a [Incident],
    /// Ce que la personne faisait, par clé d'incident.
    pub notes: &'a BTreeMap<String, String>,
    pub jours: u32,
}

/// Une ligne du journal des réglages : l'heure (celle du PC) et le texte.
fn lire_la_ligne(ligne: &str) -> Option<(PrimitiveDateTime, &str)> {
    let (heure, texte) = ligne.split_at_checked(19)?;
    let date = heure.get(..10)?;
    let horloge = heure.get(11..)?;
    let mut d = date.split('-');
    let (annee, mois, jour) = (d.next()?, d.next()?, d.next()?);
    let mut h = horloge.split(':');
    let (heures, minutes, secondes) = (h.next()?, h.next()?, h.next()?);
    let date = Date::from_calendar_date(
        annee.parse().ok()?,
        Month::try_from(mois.parse::<u8>().ok()?).ok()?,
        jour.parse().ok()?,
    )
    .ok()?;
    let heure = Time::from_hms(
        heures.parse().ok()?,
        minutes.parse().ok()?,
        secondes.parse().ok()?,
    )
    .ok()?;
    Some((PrimitiveDateTime::new(date, heure), texte.strip_prefix(' ')?))
}

fn lire_le_journal(journal: &[String]) -> Vec<(PrimitiveDateTime, &str)> {
    journal.iter().filter_map(|l| lire_la_ligne(l)).collect()
}

fn naif(le: OffsetDateTime) -> PrimitiveDateTime {
    PrimitiveDateTime::new(le.date(), le.time())
}

/// « Appliqué : GPU +145 MHz (avant : …) » devient « GPU +145 MHz ».
fn sans_le_rappel(texte: &str) -> &str {
    texte.split(" (avant : ").next().unwrap_or(texte)
}

/// Le réglage en place à un instant : celui de la dernière ligne « Appliqué » ou « Réappliqué » avant lui.
#[must_use]
pub fn reglage_a(journal: &[String], le: OffsetDateTime) -> Option<String> {
    let instant = naif(le);
    lire_le_journal(journal)
        .into_iter()
        .filter(|(quand, _)| *quand <= instant)
        .filter_map(|(quand, texte)| {
            let reglage = texte
                .strip_prefix("Appliqué : ")
                .or_else(|| texte.strip_prefix("Réappliqué : "))?;
            Some((quand, sans_le_rappel(reglage).trim().to_owned()))
        })
        .max_by_key(|(quand, _)| *quand)
        .map(|(_, reglage)| reglage)
}

/// Les changements de réglage, sans le bruit : ni les réapplications à l'ouverture de session (comptées à part), ni
/// le rappel « (avant : … ) » de chaque ligne, ni une ligne qui repose le réglage déjà en place.
fn changements(journal: &[(PrimitiveDateTime, &str)]) -> Vec<(PrimitiveDateTime, String)> {
    let mut gardes: Vec<(PrimitiveDateTime, String)> = Vec::new();
    for (quand, texte) in journal {
        if texte.starts_with("Réappliqué") {
            continue;
        }
        let montre = sans_le_rappel(texte);
        if gardes.last().is_some_and(|(_, avant)| avant == montre) {
            continue;
        }
        gardes.push((*quand, montre.to_owned()));
    }
    gardes
}

/// Les données d'une ligne du pilote, lisibles : les longues suites de zéros sont résumées (« 0 ×28 »), et un chemin
/// sous un profil d'utilisateur perd le nom de l'utilisateur.
#[must_use]
pub fn compacter(donnees: &str) -> String {
    let champs: Vec<&str> = donnees.split(" | ").collect();
    let mut gardes: Vec<String> = Vec::new();
    let mut i = 0;
    while i < champs.len() {
        let mut suite = 1;
        while champs.get(i).is_some_and(|c| *c == "0") && champs.get(i + suite).is_some_and(|c| *c == "0") {
            suite += 1;
        }
        if champs.get(i).is_some_and(|c| *c == "0") && suite >= 4 {
            gardes.push(format!("0 ×{suite}"));
            i += suite;
        } else {
            gardes.push(champs.get(i).map(|c| (*c).to_owned()).unwrap_or_default());
            i += 1;
        }
    }
    sans_le_nom_d_utilisateur(&gardes.join(" | "))
}

/// `C:\Users\marie\x` devient `C:\Users\…\x`.
fn sans_le_nom_d_utilisateur(texte: &str) -> String {
    const MARQUE: &str = r"\users\";
    let minuscules = texte.to_lowercase();
    let mut sortie = String::new();
    let mut depuis = 0;
    // Le texte en minuscules garde les mêmes positions tant qu'aucune lettre ne change de taille : sinon, on s'abstient.
    if minuscules.len() != texte.len() {
        return texte.to_owned();
    }
    while let Some(trouve) = minuscules[depuis..].find(MARQUE) {
        let debut = depuis + trouve + MARQUE.len();
        sortie.push_str(&texte[depuis..debut]);
        let fin = texte[debut..]
            .find(['\\', '|', '"'])
            .map_or(texte.len(), |p| debut + p);
        sortie.push('…');
        depuis = fin;
    }
    sortie.push_str(&texte[depuis..]);
    sortie
}

fn jour_de_la_semaine(jour: Weekday) -> &'static str {
    match jour {
        Weekday::Monday => "lundi",
        Weekday::Tuesday => "mardi",
        Weekday::Wednesday => "mercredi",
        Weekday::Thursday => "jeudi",
        Weekday::Friday => "vendredi",
        Weekday::Saturday => "samedi",
        Weekday::Sunday => "dimanche",
    }
}

fn date_et_heure(le: OffsetDateTime) -> String {
    format!(
        "{:02}/{:02}/{:04} à {:02}:{:02}",
        le.day(),
        u8::from(le.month()),
        le.year(),
        le.hour(),
        le.minute()
    )
}

/// Le rapport, prêt à coller.
#[must_use]
pub fn construire(e: &Entree<'_>) -> String {
    // `write!` sur une chaîne ne peut pas échouer.
    let mut r = String::new();
    let journal = lire_le_journal(e.journal);
    let depuis = naif(e.genere_le) - time::Duration::days(i64::from(e.jours));
    let _ = writeln!(r, "# Incidents du pilote graphique : rapport Aria Cockpit\n");
    let _ = writeln!(
        r,
        "Je règle ma carte graphique (limite de puissance, plafond et décalages de fréquence) avec Aria Cockpit. Voici \
         les incidents que le pilote NVIDIA a notés dans le journal Système de Windows, avec le réglage en place à \
         chaque fois et ce que je faisais. Aide-moi à comprendre s'ils viennent de mon réglage, et quoi changer pour \
         le rendre stable.\n"
    );
    let _ = writeln!(
        r,
        "Rapport du {}, sur les {} derniers jours. Aria Cockpit {}.\n",
        date_et_heure(e.genere_le),
        e.jours,
        e.version_appli
    );

    let _ = writeln!(r, "## Matériel\n");
    let _ = writeln!(r, "- Carte graphique : {}", e.carte);
    let _ = writeln!(r, "- Pilote NVIDIA : {}", e.pilote);
    let _ = writeln!(r, "- Système : {}\n", e.windows);

    let _ = writeln!(r, "## Réglage\n");
    let pose = e
        .pose_le
        .map_or(String::new(), |p| format!(" (posé le {})", date_et_heure(p)));
    let _ = writeln!(r, "- En place : {}{pose}", e.en_place.unwrap_or("illisible"));
    let _ = writeln!(
        r,
        "- Valeurs d'usine : {}",
        e.usine.unwrap_or("aucun réglage d'Aria enregistré")
    );
    if let Some(equilibre) = e.equilibre {
        let _ = writeln!(r, "- Assistant Équilibre : {equilibre}");
    }
    let ventilateurs = e.courbe.map_or_else(
        || "pilote NVIDIA (automatique)".to_owned(),
        |nom| format!("courbe « {nom} » tenue par Aria"),
    );
    let _ = writeln!(r, "- Ventilateurs : {ventilateurs}");
    for (nom, reglage) in e.profils {
        let _ = writeln!(r, "- Profil enregistré « {nom} » : {reglage}");
    }
    let _ = writeln!(
        r,
        "\nLecture : « GPU +145 MHz » décale la courbe fréquence/tension (undervolt ou overclock selon le plafond), \
         « plafond » borne la fréquence, « mémoire +750 MHz » pousse la mémoire vidéo.\n"
    );

    let _ = writeln!(r, "## Historique des réglages\n");
    let recents: Vec<(PrimitiveDateTime, &str)> =
        journal.iter().filter(|(q, _)| *q >= depuis).copied().collect();
    let changes = changements(&recents);
    let reappliques = recents
        .iter()
        .filter(|(_, t)| t.starts_with("Réappliqué"))
        .count();
    if changes.is_empty() {
        let _ = writeln!(r, "Aucun changement de réglage sur la période.");
    }
    if changes.len() > CHANGEMENTS_MAX {
        let _ = writeln!(
            r,
            "- ({} changements plus anciens non listés : paliers d'essai de l'assistant, pour la plupart.)",
            changes.len() - CHANGEMENTS_MAX
        );
    }
    for (quand, texte) in changes.iter().skip(changes.len().saturating_sub(CHANGEMENTS_MAX)) {
        let _ = writeln!(
            r,
            "- {:02}/{:02} {:02}:{:02} : {texte}",
            quand.day(),
            u8::from(quand.month()),
            quand.hour(),
            quand.minute()
        );
    }
    if reappliques > 0 {
        let _ = writeln!(
            r,
            "- Le réglage gardé a été réappliqué {reappliques} fois à l'ouverture de session."
        );
    }

    let _ = writeln!(r, "\n## Incidents ({})\n", e.incidents.len());
    if e.incidents.is_empty() {
        let _ = writeln!(r, "Aucun incident du pilote sur la période.");
    }
    for (rang, incident) in e.incidents.iter().enumerate() {
        let le = incident.le;
        let _ = writeln!(
            r,
            "### {}. {} {:02}/{:02}/{:04} à {:02}:{:02}:{:02} : {}\n",
            rang + 1,
            jour_de_la_semaine(le.weekday()),
            le.day(),
            u8::from(le.month()),
            le.year(),
            le.hour(),
            le.minute(),
            le.second(),
            incident.genre.decrire()
        );
        let reglage = reglage_a(e.journal, le)
            .unwrap_or_else(|| "inconnu (aucun réglage d'Aria noté avant)".to_owned());
        let _ = writeln!(r, "- Réglage en place à ce moment-là : {reglage}");
        let note = e
            .notes
            .get(&cle(le))
            .filter(|n| !n.trim().is_empty())
            .map_or("non précisé", String::as_str);
        let _ = writeln!(r, "- Ce que je faisais : {note}");
        let _ = writeln!(r, "- Lignes du pilote ({}) :", incident.lignes.len());
        for ligne in &incident.lignes {
            let _ = writeln!(
                r,
                "  - {:02}:{:02}:{:02} {} {} : {}",
                ligne.le.hour(),
                ligne.le.minute(),
                ligne.le.second(),
                ligne.source,
                ligne.identifiant,
                compacter(&ligne.donnees)
            );
        }
        r.push('\n');
    }

    let _ = writeln!(r, "## Ce que j'attends\n");
    let _ = writeln!(
        r,
        "1. Pour chaque incident : est-il plausiblement lié au réglage en place, ou est-ce une erreur qui existe aussi \
         sans réglage ?"
    );
    let _ = writeln!(
        r,
        "2. Quel réglage essayer ensuite (quel paramètre baisser, de combien), et comment vérifier qu'il tient."
    );
    let _ = writeln!(
        r,
        "3. Ce qu'il te manque pour conclure, si ces informations ne suffisent pas."
    );
    r
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::incidents::{Evenement, grouper};

    fn journal() -> Vec<String> {
        [
            "2026-12-09 20:00:00 Appliqué : puissance 320 W, GPU +100 MHz (avant : puissance 320 W)",
            "2026-12-10 08:00:00 Réappliqué : puissance 320 W, GPU +100 MHz",
            "2026-12-10 20:59:00 Appliqué : puissance 320 W, GPU +145 MHz (avant : GPU +100 MHz)",
            "n'importe quoi",
            "2026-12-10 21:10:00 Appliqué : puissance 320 W, GPU +145 MHz (avant : GPU +145 MHz)",
        ]
        .iter()
        .map(ToString::to_string)
        .collect()
    }

    fn evenement(le: OffsetDateTime, source: &str, id: u32, donnees: &str) -> Evenement {
        Evenement {
            le,
            source: source.to_owned(),
            identifiant: id,
            donnees: donnees.to_owned(),
        }
    }

    #[test]
    fn le_reglage_en_place_est_celui_de_la_derniere_ligne_avant_l_incident() {
        let journal = journal();
        assert_eq!(
            reglage_a(&journal, datetime!(2026-12-10 21:00:30 +01:00)).as_deref(),
            Some("puissance 320 W, GPU +145 MHz")
        );
        assert_eq!(
            reglage_a(&journal, datetime!(2026-12-10 09:00:00 +01:00)).as_deref(),
            Some("puissance 320 W, GPU +100 MHz")
        );
        assert_eq!(reglage_a(&journal, datetime!(2026-12-01 09:00:00 +01:00)), None);
    }

    #[test]
    fn les_zeros_se_resument_et_le_nom_d_utilisateur_disparait() {
        assert_eq!(
            compacter("a | 0 | 0 | 0 | 0 | 0 | b | 0 | 0 | c"),
            "a | 0 ×5 | b | 0 | 0 | c"
        );
        assert_eq!(
            compacter(r"C:\Users\Marie Dupont\AppData\x | \Device\Video3 | C:\USERS\paul"),
            r"C:\Users\…\AppData\x | \Device\Video3 | C:\USERS\…"
        );
    }

    #[test]
    fn le_rapport_dit_le_reglage_la_note_et_les_lignes_sans_rien_d_identifiant() {
        let le = datetime!(2026-12-10 21:00:05 +01:00);
        let incidents = grouper(vec![
            evenement(le, "Display", 4101, r"\Device\Video3 | C:\Users\Marie\x"),
            evenement(
                le + time::Duration::seconds(2),
                "nvlddmkm",
                13,
                "Graphics Exception",
            ),
        ]);
        let mut notes = BTreeMap::new();
        notes.insert(
            "2026-12-10T21:00:05".to_owned(),
            "en jeu, sur un titre lourd".to_owned(),
        );
        let profils = vec![("Nuit".to_owned(), "puissance 250 W".to_owned())];
        let journal = journal();
        let texte = construire(&Entree {
            genere_le: datetime!(2026-12-11 10:00:00 +01:00),
            version_appli: "0.31.0",
            carte: "NVIDIA GeForce RTX 4080 SUPER",
            pilote: "621.40",
            windows: "Windows 11 Pro 25H2",
            en_place: Some("puissance 320 W, GPU +145 MHz"),
            pose_le: Some(datetime!(2026-12-10 20:59:00 +01:00)),
            usine: Some("puissance 320 W"),
            equilibre: Some("Équilibre du 09/12 : GPU +145 MHz"),
            courbe: None,
            profils: &profils,
            journal: &journal,
            incidents: &incidents,
            notes: &notes,
            jours: 30,
        });
        for attendu in [
            "## Incidents (1)",
            "jeudi 10/12/2026 à 21:00:05 : pilote relancé par Windows",
            "- Réglage en place à ce moment-là : puissance 320 W, GPU +145 MHz",
            "- Ce que je faisais : en jeu, sur un titre lourd",
            "- Lignes du pilote (2) :",
            r"  - 21:00:05 Display 4101 : \Device\Video3 | C:\Users\…",
            "- Ventilateurs : pilote NVIDIA (automatique)",
            "- Profil enregistré « Nuit » : puissance 250 W",
            "- Le réglage gardé a été réappliqué 1 fois à l'ouverture de session.",
        ] {
            assert!(texte.contains(attendu), "manque : {attendu}\n{texte}");
        }
        assert!(!texte.contains("Marie"), "{texte}");
        // La ligne de 21:10 repose le même réglage : ce n'est pas un changement de plus.
        assert!(!texte.contains("21:10"), "{texte}");
    }

    #[test]
    fn sans_incident_le_rapport_le_dit() {
        let notes = BTreeMap::new();
        let texte = construire(&Entree {
            genere_le: datetime!(2026-12-11 10:00:00 +01:00),
            version_appli: "0.31.0",
            carte: "x",
            pilote: "1",
            windows: "w",
            en_place: None,
            pose_le: None,
            usine: None,
            equilibre: None,
            courbe: Some("Calme"),
            profils: &[],
            journal: &[],
            incidents: &[],
            notes: &notes,
            jours: 30,
        });
        assert!(texte.contains("Aucun incident du pilote sur la période."));
        assert!(texte.contains("Aucun changement de réglage sur la période."));
        assert!(texte.contains("courbe « Calme » tenue par Aria"));
        assert!(texte.contains("- En place : illisible"));
    }
}
