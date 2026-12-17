//! Reprise, sur place, des données de la version C# (0.30 et avant) : le dossier `.Aria-Cockpit` reste le même.
//! Le socle le copie dans `sauvegardes\` avant d'appeler [`reprendre`], et ne le fait qu'une fois.
//!
//! Ici, seuls les réglages changent de forme : le fond animé et la recherche de mises à jour gardent leur nom, les
//! durées de conservation passent sous la clé `appli`. Le journal se relit tel quel. Les autres fichiers (profils,
//! courbes de ventilation, sauvegardes, rapports) restent à leur place : les pages qui les lisent s'en chargent.
//!
//! Le dossier de données d'une appli élevée est traité comme non fiable : chaque valeur est typée et bornée.

use std::fs;
use std::io::Read;
use std::path::Path;

use aria_coeur::reprise::Bilan;
use aria_coeur::{Dossier, Reglages, journal};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Le nom des réglages jusqu'à la 0.26.
const ANCIENS_REGLAGES: &str = "parametres.json";

/// Les genres d'opérations que la version C# écrivait au journal ; ni l'installation ni le lancement d'une version
/// sur le socle n'en écrivent.
const GENRES_030: [&str; 6] = [
    "optimisation",
    "restauration",
    "mises-a-jour",
    "nettoyage",
    "reglage-gpu",
    "simulation",
];

/// Les réglages de la version C# font quelques centaines d'octets : au-delà, le fichier n'est pas lu.
const TAILLE_MAX: u64 = 64 * 1024;

/// Combien de temps Aria Cockpit garde ses rapports et ses sauvegardes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Conservation {
    /// Rapports et fiches PC gardés ce nombre de mois.
    pub rapports_mois: u32,
    /// Sauvegardes gardées ce nombre de mois…
    pub sauvegardes_mois: u32,
    /// … sauf les plus récentes, toujours gardées.
    pub sauvegardes_gardees: u32,
}

impl Default for Conservation {
    fn default() -> Self {
        Self {
            rapports_mois: 6,
            sauvegardes_mois: 12,
            sauvegardes_gardees: 10,
        }
    }
}

/// Les réglages propres à Aria Cockpit, sous la clé `appli` de `reglages.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglagesCockpit {
    /// Les durées de conservation.
    pub conservation: Conservation,
}

/// Reprend depuis `copie` les réglages de la version C#, et dit ce qui n'a pas d'équivalent.
pub fn reprendre(copie: &Path, dossier: &Dossier, bilan: &mut Bilan) {
    // Sur un PC neuf, le journal existe déjà : l'installation vient d'y écrire. Seule une opération de la version C#
    // dit qu'il y avait quelque chose à reprendre.
    if journal::lire(&Dossier::a(copie))
        .iter()
        .any(|o| GENRES_030.contains(&o.genre.as_str()))
    {
        bilan.repris.push("le journal des opérations".to_owned());
    }
    let nom = ["reglages.json", ANCIENS_REGLAGES]
        .into_iter()
        .find(|nom| copie.join(nom).is_file());
    let Some(nom) = nom else {
        return;
    };
    let Some(anciens) = lire_objet(&copie.join(nom)) else {
        bilan
            .non_repris
            .push(format!("{nom} : illisible, les réglages repartent par défaut"));
        return;
    };
    // `format` est écrit par la nouvelle version : ces réglages n'ont rien à reprendre.
    if anciens.get("format").is_some() {
        return;
    }
    let mut reglages = Reglages::depuis_valeur(&anciens).reglages;
    let appli = ReglagesCockpit {
        conservation: conservation(&anciens),
    };
    let enregistre = reglages
        .regler_l_appli(&appli)
        .and_then(|()| reglages.enregistrer(dossier).map_err(|e| e.to_string()));
    match enregistre {
        Ok(()) => bilan.repris.push("les réglages de l'appli".to_owned()),
        Err(raison) => bilan.non_repris.push(format!("{nom} : {raison}")),
    }
    if anciens
        .get("Close")
        .and_then(Value::as_str)
        .is_some_and(|c| c != "Auto")
    {
        bilan.non_repris.push(
            "le choix de ce que fait la croix de la fenêtre : elle range maintenant Aria Cockpit dans son icône"
                .to_owned(),
        );
    }
    if anciens.get("proposerInstallation").and_then(Value::as_bool) == Some(false) {
        bilan
            .non_repris
            .push("l'usage sans installation : Aria Cockpit s'installe dans Program Files".to_owned());
    }
}

/// L'objet JSON du fichier ; `None` s'il est trop gros, illisible, ou n'est pas un objet.
fn lire_objet(chemin: &Path) -> Option<Value> {
    let mut texte = String::new();
    fs::File::open(chemin)
        .ok()?
        .take(TAILLE_MAX + 1)
        .read_to_string(&mut texte)
        .ok()?;
    if u64::try_from(texte.len()).ok()? > TAILLE_MAX {
        return None;
    }
    // .NET écrit parfois un BOM en tête, que serde refuse.
    let valeur: Value = serde_json::from_str(texte.trim_start_matches('\u{feff}')).ok()?;
    valeur.is_object().then_some(valeur)
}

/// Les durées de la version C#, dans les mêmes bornes qu'elle ; la valeur par défaut pour un champ absent ou faux.
fn conservation(anciens: &Value) -> Conservation {
    let defaut = Conservation::default();
    let lire = |cle: &str, defaut: u32, maximum: u32| {
        anciens.get(cle).and_then(Value::as_i64).map_or(defaut, |n| {
            u32::try_from(n.clamp(1, i64::from(maximum))).unwrap_or(defaut)
        })
    };
    Conservation {
        rapports_mois: lire("ReportsMonths", defaut.rapports_mois, 120),
        sauvegardes_mois: lire("BackupsMonths", defaut.sauvegardes_mois, 120),
        sauvegardes_gardees: lire("KeepBackups", defaut.sauvegardes_gardees, 100),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aria_coeur::{Vitesse, reprise};

    /// Un dossier de données tel que la version C# le laisse.
    fn ancien(fichiers: &[(&str, &str)]) -> (tempfile::TempDir, Dossier) {
        let temp = tempfile::tempdir().unwrap();
        let dossier = Dossier::a(temp.path().join(".Aria-Cockpit"));
        dossier.preparer().unwrap();
        for (nom, contenu) in fichiers {
            let chemin = dossier.racine().join(nom);
            fs::create_dir_all(chemin.parent().unwrap()).unwrap();
            fs::write(chemin, contenu).unwrap();
        }
        (temp, dossier)
    }

    fn passer(dossier: &Dossier) -> Bilan {
        reprise::une_fois(dossier, dossier.racine(), reprendre)
            .unwrap()
            .unwrap()
    }

    const REGLAGES_030: &str = r#"{
  "Close": "Auto",
  "NotifyOnHide": true,
  "ReportsMonths": 3,
  "BackupsMonths": 24,
  "KeepBackups": 5,
  "fond": { "actif": false, "vitesse": "rapide", "minimum": 1, "maximum": 8 },
  "chercherMisesAJour": false,
  "proposerInstallation": true
}"#;

    #[test]
    fn les_reglages_de_la_030_sont_repris() {
        let (_temp, dossier) = ancien(&[("reglages.json", REGLAGES_030)]);
        let bilan = passer(&dossier);
        let reglages = Reglages::charger(&dossier);
        assert!(!reglages.fond.actif);
        assert_eq!(reglages.fond.vitesse, Vitesse::Rapide);
        assert_eq!((reglages.fond.minimum, reglages.fond.maximum), (1, 8));
        assert!(!reglages.chercher_mises_a_jour);
        let appli: ReglagesCockpit = reglages.de_l_appli();
        assert_eq!(
            appli.conservation,
            Conservation {
                rapports_mois: 3,
                sauvegardes_mois: 24,
                sauvegardes_gardees: 5
            }
        );
        assert_eq!(bilan.repris, ["les réglages de l'appli"]);
        assert!(bilan.non_repris.is_empty(), "{:?}", bilan.non_repris);
    }

    #[test]
    fn l_ancien_nom_des_reglages_est_lu_a_defaut() {
        let (_temp, dossier) = ancien(&[("parametres.json", "\u{feff}{\"ReportsMonths\": 2}")]);
        passer(&dossier);
        let appli: ReglagesCockpit = Reglages::charger(&dossier).de_l_appli();
        assert_eq!(appli.conservation.rapports_mois, 2);
    }

    #[test]
    fn des_valeurs_hostiles_sont_ramenees_dans_les_bornes() {
        let (_temp, dossier) = ancien(&[(
            "reglages.json",
            r#"{"ReportsMonths": -4, "BackupsMonths": 99999999999, "KeepBackups": "beaucoup"}"#,
        )]);
        passer(&dossier);
        let appli: ReglagesCockpit = Reglages::charger(&dossier).de_l_appli();
        assert_eq!(
            appli.conservation,
            Conservation {
                rapports_mois: 1,
                sauvegardes_mois: 120,
                sauvegardes_gardees: 10
            }
        );
    }

    #[test]
    fn un_fichier_abime_ou_enorme_est_dit_et_laisse_en_copie() {
        let enorme = format!("{{\"x\": \"{}\"}}", "a".repeat(70_000));
        for contenu in ["pas du json", "[1, 2]", enorme.as_str()] {
            let (_temp, dossier) = ancien(&[("reglages.json", contenu)]);
            let bilan = passer(&dossier);
            assert_eq!(bilan.non_repris.len(), 1);
            let copie = Path::new(&bilan.copie).join("reglages.json");
            assert_eq!(fs::read_to_string(copie).unwrap(), contenu);
        }
    }

    #[test]
    fn ce_qui_n_a_plus_d_equivalent_est_dit() {
        let (_temp, dossier) = ancien(&[(
            "reglages.json",
            r#"{"Close": "AlwaysQuit", "proposerInstallation": false}"#,
        )]);
        assert_eq!(passer(&dossier).non_repris.len(), 2);
    }

    #[test]
    fn un_pc_neuf_n_annonce_aucune_reprise() {
        let (_temp, dossier) = ancien(&[]);
        // Ce que l'installation puis le premier lancement ont déjà écrit quand la reprise passe.
        journal::consigner(&dossier, "installation", "version installée dans Program Files");
        journal::consigner(&dossier, "lancement", "Aria Cockpit");
        let bilan = passer(&dossier);
        assert!(bilan.repris.is_empty(), "{:?}", bilan.repris);
        assert!(bilan.non_repris.is_empty(), "{:?}", bilan.non_repris);
    }

    #[test]
    fn le_journal_de_la_030_est_repris_meme_apres_la_ligne_d_installation() {
        let (_temp, dossier) = ancien(&[(
            "journal.json",
            r#"[{"date": "2026-11-13T14:56:02.1234567+01:00", "type": "nettoyage", "bilan": "2 Go", "rapport": "b.txt"}]"#,
        )]);
        journal::consigner(&dossier, "installation", "version installée dans Program Files");
        assert_eq!(passer(&dossier).repris, ["le journal des opérations"]);
    }

    #[test]
    fn le_journal_et_les_fichiers_gpu_restent_lisibles_a_leur_place() {
        let (_temp, dossier) = ancien(&[
            (
                "journal.json",
                r#"[{"date": "2026-11-13T14:56:02.1234567+01:00", "type": "optimisation", "bilan": "3 réglages", "rapport": "a.txt"}]"#,
            ),
            ("equilibre.json", "{}"),
            ("Sauvegardes/sauvegarde_2026-10-07_230819.json", "{}"),
        ]);
        let bilan = passer(&dossier);
        assert_eq!(bilan.repris, ["le journal des opérations"]);
        assert!(journal::lire(&dossier).iter().any(|o| o.bilan == "3 réglages"));
        assert!(dossier.racine().join("equilibre.json").is_file());
        assert!(
            dossier
                .sauvegardes()
                .join("sauvegarde_2026-10-07_230819.json")
                .is_file()
        );
    }
}
