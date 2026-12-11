//! Une mesure : le banc d'essai tourne dans son propre processus pendant qu'on relève la carte chaque seconde. Lecture
//! seule : rien n'est réglé ici.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::banc::Rapport;
use super::mesure::{Echantillon, Statistiques};

/// Démarrage du banc (shaders, image de référence) et chauffe, avant les images mesurées.
pub const AVANCE_DU_BANC: Duration = Duration::from_secs(6);
/// De plus que la durée relevée, pour que le banc couvre toute la mesure.
pub const MARGE_DU_BANC: Duration = Duration::from_secs(5);
/// Au-delà de la durée prévue, le banc est jugé bloqué.
const DELAI_DE_GRACE: Duration = Duration::from_secs(120);
const PAS: Duration = Duration::from_millis(100);
/// Le rapport du banc fait quelques kilo-octets : au-delà, ce n'en est plus un.
const SORTIE_MAX: u64 = 8 * 1024 * 1024;

/// Ce qu'on lance et combien de temps on relève.
pub struct Mesure<'a> {
    pub programme: &'a Path,
    pub arguments: &'a [String],
    /// Attente avant le premier relevé.
    pub avance: Duration,
    /// Durée relevée.
    pub duree: Duration,
}

fn arreter_le_banc(enfant: &mut Child) {
    // Déjà fini ou refusant de mourir : rien de plus à faire.
    let _ = enfant.kill();
    let _ = enfant.wait();
}

/// Lance le banc, relève la carte et attend le rapport. `arret` l'interrompt ; `progres` reçoit les secondes relevées.
#[must_use]
pub fn mesurer(
    mesure: &Mesure<'_>,
    relever: &mut dyn FnMut() -> Echantillon,
    arret: &AtomicBool,
    progres: &mut dyn FnMut(u64),
) -> (Rapport, Statistiques) {
    let lancement = Command::new(mesure.programme)
        .args(mesure.arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut enfant = match lancement {
        Ok(enfant) => enfant,
        Err(e) => {
            return (
                Rapport::manquant(&format!("Le banc d'essai n'a pas pu démarrer : {e}")),
                Statistiques::default(),
            );
        }
    };
    laisser_au_premier_plan(&enfant);
    // La sortie se lit à côté : un tuyau plein bloquerait le banc.
    let sortie = enfant.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut octets = Vec::new();
            let _ = s.take(SORTIE_MAX).read_to_end(&mut octets);
            String::from_utf8_lossy(&octets).into_owned()
        })
    });
    let depart = Instant::now();
    let limite = mesure.avance + mesure.duree + DELAI_DE_GRACE;
    let mut echantillons = Vec::new();
    let mut prochain = mesure.avance;
    let fin_des_releves = mesure.avance + mesure.duree;
    loop {
        if arret.load(Ordering::Relaxed) {
            arreter_le_banc(&mut enfant);
            let rapport = Rapport {
                statut: "interrompu".to_owned(),
                ..Rapport::default()
            };
            return (rapport, Statistiques::de(&echantillons));
        }
        // Une erreur d'attente se traite comme une fin : le rapport, absent, le dira.
        if !matches!(enfant.try_wait(), Ok(None)) {
            break;
        }
        let ecoule = depart.elapsed();
        if ecoule >= limite {
            arreter_le_banc(&mut enfant);
            return (
                Rapport::manquant("Le banc d'essai ne s'est pas terminé à temps : arrêté."),
                Statistiques::de(&echantillons),
            );
        }
        if ecoule >= prochain && ecoule < fin_des_releves {
            echantillons.push(relever());
            prochain += Duration::from_secs(1);
            progres(echantillons.len() as u64);
        }
        std::thread::sleep(PAS);
    }
    let texte = sortie.and_then(|t| t.join().ok()).unwrap_or_default();
    (Rapport::lire(&texte), Statistiques::de(&echantillons))
}

/// Le banc peut prendre le premier plan : en arrière-plan, le pilote le bride et la mesure est faussée.
fn laisser_au_premier_plan(enfant: &Child) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        // SAFETY : un identifiant de processus, aucun pointeur.
        #[allow(unsafe_code)]
        let _ = unsafe { AllowSetForegroundWindow(enfant.id()) };
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Un faux banc : attend, puis écrit le rapport donné.
    fn faux_banc(dossier: &Path, secondes: u32, rapport: &str) -> std::io::Result<Vec<String>> {
        std::fs::write(dossier.join("rapport.json"), rapport)?;
        let script = dossier.join("banc.cmd");
        let texte = format!(
            "@echo off\r\nping -n {} 127.0.0.1 >nul\r\ntype \"%~dp0rapport.json\"\r\n",
            secondes + 1
        );
        std::fs::write(&script, texte)?;
        Ok(vec!["/c".to_owned(), script.to_string_lossy().into_owned()])
    }

    fn essai(secondes: u32, arret: bool) -> std::io::Result<(Rapport, Statistiques)> {
        let dossier = tempfile::tempdir()?;
        let arguments = faux_banc(dossier.path(), secondes, "{\"statut\":\"terminé\"}")?;
        let programme = PathBuf::from("cmd.exe");
        let mesure = Mesure {
            programme: &programme,
            arguments: &arguments,
            avance: Duration::ZERO,
            duree: Duration::from_secs(30),
        };
        let mut relever = || Echantillon {
            charge: Some(99),
            frequence: Some(2700),
            ..Echantillon::default()
        };
        Ok(mesurer(
            &mesure,
            &mut relever,
            &AtomicBool::new(arret),
            &mut |_| {},
        ))
    }

    #[test]
    fn la_carte_est_relevee_tant_que_le_banc_tourne() {
        let (rapport, statistiques) = essai(2, false).unwrap();
        assert!(rapport.termine(), "{rapport:?}");
        assert!(
            (2..=4).contains(&statistiques.secondes_actives),
            "{statistiques:?}"
        );
    }

    #[test]
    fn un_arret_demande_coupe_le_banc() {
        let depart = Instant::now();
        let (rapport, _) = essai(20, true).unwrap();
        assert!(rapport.interrompu());
        assert!(depart.elapsed() < Duration::from_secs(10));
    }

    /// Avec le vrai banc, huit secondes de calcul vérifié, sans rien régler : `ARIA_APPLI` donne le chemin de l'exe.
    #[test]
    #[ignore = "fait travailler la carte de ce PC"]
    fn le_vrai_banc_se_lance_et_se_releve() {
        let programme = PathBuf::from(std::env::var("ARIA_APPLI").unwrap());
        let arguments: Vec<String> = ["--banc", "--calcul", "--duree", "8"].map(str::to_owned).to_vec();
        let mesure = Mesure {
            programme: &programme,
            arguments: &arguments,
            avance: Duration::from_secs(2),
            duree: Duration::from_secs(8),
        };
        let carte = aria_pc::carte_gpu::Carte::ouvrir().unwrap();
        let mut relever = || Echantillon::de(carte.relever());
        let (rapport, statistiques) = mesurer(&mesure, &mut relever, &AtomicBool::new(false), &mut |_| {});
        println!("{} {:?}", rapport.statut, rapport.stabilite);
        println!("{statistiques:?}");
        assert!(rapport.termine() && !rapport.instable(), "{rapport:?}");
        assert!(statistiques.secondes_actives > 0);
    }

    #[test]
    fn un_banc_absent_est_dit() {
        let mesure = Mesure {
            programme: Path::new("C:\\introuvable\\banc.exe"),
            arguments: &[],
            avance: Duration::ZERO,
            duree: Duration::from_secs(1),
        };
        let (rapport, _) = mesurer(
            &mesure,
            &mut Echantillon::default,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(rapport.erreurs.iter().any(|e| e.contains("n'a pas pu démarrer")));
    }
}
