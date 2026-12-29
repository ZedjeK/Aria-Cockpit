//! Aria Cockpit : l'exe Windows. Le socle (crate aria-coeur, fonction `fenetre`) prépare le dossier de données,
//! propose l'installation, ouvre la fenêtre Tauri et tient tout le contrat ; l'appli lui donne son identité et ses
//! propres commandes, listées dans build.rs.

// Pas de console derrière la fenêtre, sauf en débogage.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assistant;
mod bandeau;
mod console;
mod deverrouillage;
mod doublons;
mod droits;
mod espace;
mod essai_du_banc;
mod menage;
mod mises_a_jour;
mod mon_pc;
mod nettoyage;
mod optimisation;
mod protege;
mod reglage_gpu;
mod reprise;
mod transition;
mod travaux;
mod ventilation;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use aria_coeur::fenetre::icone::EntreeMenu;
use aria_coeur::fenetre::{self, Appli};
use aria_coeur::identite::Identite;

/// La promesse de l'appli, en une phrase.
// Laissée sur une ligne quelle que soit sa longueur : init.ps1 y écrit une promesse de 200 caractères au plus, et
// rustfmt couperait la ligne au-delà de la largeur fixée par rustfmt.toml (issue #57).
#[rustfmt::skip]
const PROMESSE: &str = "Le tableau de bord de ton PC de jeu : il analyse le matériel, surveille la carte graphique et propose les bons réglages Windows et NVIDIA.";

/// Ce que l'appli dit d'elle-même, rempli par init.ps1.
const IDENTITE: Identite = Identite {
    nom: "Cockpit",
    promesse: PROMESSE,
    // La version de `[workspace.package]` dans Cargo.toml : celle de l'appli, pas celle du socle.
    version: env!("CARGO_PKG_VERSION"),
    en_fond: true,
};

/// Les lignes de l'appli dans le menu de l'icône de notification (appli en arrière-plan). À adapter : « Agir sans
/// ouvrir » (`EntreeMenu::agir`, fait par `Appli::sur_menu`) et « Aller à » (`EntreeMenu::aller_a`, une page de
/// l'interface). Voir socle/LISEZ-MOI.md du modèle, « Icône de notification : état et menu ».
const MENU_ICONE: &[EntreeMenu] = &[
    EntreeMenu::aller_a("monpc", "Mon PC"),
    EntreeMenu::aller_a("diagnostic", "Diagnostic"),
    EntreeMenu::aller_a("optimisation", "Optimisation"),
    EntreeMenu::aller_a("nettoyage", "Nettoyage"),
    EntreeMenu::aller_a("espace", "Espace disque"),
    EntreeMenu::aller_a("restauration", "Restauration"),
];

// L'état de l'icône de notification, lui, vient de l'appli : à chaque changement de son métier (un service démarre,
// s'arrête, demande attention), elle appelle `fenetre::icone::changer`. Sans cet appel, l'icône reste délavée sur
// « Rien d'actif », même quand l'appli travaille.

fn main() -> ExitCode {
    // Avant tout : appli élevée, ses bibliothèques ne se chargent que depuis System32 (décision 0017).
    fenetre::proteger_lancement();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // Le banc d'essai tourne dans ce processus à part, sans fenêtre de l'appli ni accès aux données.
    if let Some((premier, reste)) = arguments.split_first()
        && premier == "--banc"
    {
        return banc(reste);
    }
    // Les tâches planifiées de la 0.30 lancent encore l'exe avec ses anciens arguments. `--limite-charge` (ASUS et
    // Lenovo) n'est plus géré : sans cette ligne, une fenêtre s'ouvrirait à chaque ouverture de session.
    if arguments.first().is_some_and(|a| a == "--limite-charge") {
        return ExitCode::SUCCESS;
    }
    // `--tray` (démarrer avec Windows) devient `--silencieux` : la fenêtre ne s'ouvre pas à l'ouverture de session. La
    // tâche reste en vie tant que l'appli tourne : le planificateur n'arrête pas ce qu'elle a lancé.
    if arguments.first().is_some_and(|a| a == "--tray") {
        let sortie = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg(aria_coeur::demarrage::ARGUMENT_SILENCIEUX)
                .status()
        });
        return if sortie.is_ok_and(|s| s.success()) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    // Rendre à la personne les données que la 0.30 réservait aux administrateurs : la suite de son lancement avec les
    // droits, demandée par l'exe lui-même.
    if let Some((premier, reste)) = arguments.split_first()
        && premier == deverrouillage::ARGUMENT
    {
        return deverrouillage::processus(reste);
    }
    // La version console : le même exe, sans fenêtre, pour régler le PC dans un terminal.
    if let Some((premier, reste)) = arguments.split_first()
        && premier == console::ARGUMENT
    {
        return console::lancer(reste);
    }
    // La courbe de ventilation tourne dans ce processus à part : il rend les ventilateurs au pilote quand l'appli
    // disparaît, même brutalement.
    if arguments.first().is_some_and(|a| a == ventilation::ARGUMENT) {
        return ventilation::enfant();
    }
    // La tâche planifiée repose le réglage de la carte à l'ouverture de session : ni fenêtre ni socle.
    if arguments
        .first()
        .is_some_and(|a| a == aria_reglages::windows_gpu::ARGUMENT)
    {
        return reglage_gpu::au_demarrage();
    }
    // Le processus élevé est lancé par l'interface, qui a déjà fait tout cela.
    if arguments
        .first()
        .is_none_or(|a| a != aria_coeur::canal::ARGUMENT_PROCESSUS)
    {
        // La 0.30 vient peut-être de poser cette version à sa place : finir ce qu'elle ne sait pas faire.
        transition::finir();
        // Les données réservées aux administrateurs par la 0.30 : rien ne s'écrirait, pas même le cache de la fenêtre.
        if (arguments.is_empty() || aria_coeur::demarrage::est_silencieux(&arguments))
            && let Some(code) = deverrouillage::avant_la_fenetre()
        {
            return code;
        }
    }
    // « En permanence » : registre de la machine, services, pilote NVIDIA, tâches planifiées (docs/FICHE.md).
    let mut appli = Appli::new(
        tauri::generate_context!(),
        tauri::generate_handler![
            assistant::arreter_la_mesure,
            assistant::commencer_l_assistant,
            assistant::etat_de_l_assistant,
            assistant::interruption_de_l_assistant,
            assistant::reprendre_apres_interruption,
            assistant::repondre_a_l_assistant,
            essai_du_banc::tester_le_banc,
            espace::analyser_l_espace,
            espace::contenu_du_dossier,
            espace::derniere_analyse_de_l_espace,
            espace::disques_du_pc,
            espace::fichiers_du_dossier,
            espace::montrer_dans_l_explorateur,
            espace::oublier_l_espace,
            espace::carte_du_dossier,
            espace::fil_du_dossier,
            espace::plus_gros_fichiers,
            espace::types_et_ages,
            espace::chercher_dans_l_espace,
            doublons::chercher_les_doublons,
            doublons::doublons_de_l_espace,
            menage::apercu_du_menage,
            menage::mettre_a_la_corbeille,
            mises_a_jour::chercher_les_mises_a_jour_applis,
            mises_a_jour::chercher_les_mises_a_jour_windows,
            mises_a_jour::historique_de_windows_update,
            mises_a_jour::installer_les_mises_a_jour_applis,
            mises_a_jour::installer_les_mises_a_jour_windows,
            mises_a_jour::notes_de_version_d_une_appli,
            mises_a_jour::situer_le_bios,
            mises_a_jour::verifier_le_pilote_nvidia,
            mon_pc::analyser_pc,
            mon_pc::lire_la_limite_de_charge,
            nettoyage::analyser_le_nettoyage,
            nettoyage::nettoyer_le_pc,
            mon_pc::exporter_la_fiche,
            mon_pc::mesurer_la_carte,
            mon_pc::redemarrer_dans_le_bios,
            optimisation::appliquer_les_reglages,
            optimisation::creer_un_point_de_restauration,
            optimisation::examiner_la_sauvegarde,
            optimisation::lister_les_sauvegardes,
            optimisation::plan_des_reglages,
            optimisation::restaurer_la_sauvegarde,
            reglage_gpu::appliquer_le_reglage_gpu,
            reglage_gpu::enregistrer_un_profil_gpu,
            reglage_gpu::enregistrer_l_equilibre_gpu,
            reglage_gpu::etat_du_reglage_gpu,
            reglage_gpu::noter_un_incident,
            reglage_gpu::oublier_le_reglage_gpu,
            reglage_gpu::rapport_des_incidents,
            reglage_gpu::reparer_la_tache_gpu,
            reglage_gpu::revenir_au_reglage_d_origine,
            reglage_gpu::supprimer_un_profil_gpu,
            ventilation::appliquer_la_courbe,
            ventilation::direct_de_la_ventilation,
            ventilation::enregistrer_une_courbe,
            ventilation::etat_de_la_ventilation,
            ventilation::rendre_la_main_au_pilote,
            ventilation::supprimer_une_courbe
        ],
    )
    // La courbe gardée repart à l'ouverture ; les ventilateurs sont rendus au pilote à la fermeture. Le démarrage avec
    // Windows d'une 0.30 se reprend une fois.
    .preparer(|constructeur| {
        constructeur
            .plugin(ventilation::greffon())
            .plugin(transition::greffon())
    })
    // Les pages que l'appli ouvre dans le navigateur, sur clic (docs/FICHE.md, « Connexions sortantes »).
    .liens(mises_a_jour::HOTES_DES_LIENS)
    .menu_icone(MENU_ICONE)
    .empecher_mise_a_jour(|_| assistant::occupation())
    .elevee_en_permanence()
    // Ce que l'appli range à elle dans le dossier de données : « Désinstaller » le nomme avant d'effacer.
    .contenu_des_donnees(&[
        "profils GPU",
        "courbes de ventilation",
        "notes sur les incidents du pilote",
        "rapports",
    ])
    // À la désinstallation : la tâche planifiée que l'appli a posée pour le réglage GPU (le socle retire le reste).
    .a_la_desinstallation("Tâche « Profil GPU »", droits::retirer_la_tache_gpu)
    // Ce qui exige les droits, fait par un processus élevé qui vit avec l'interface.
    .operations_permanentes(droits::OPERATIONS, Some(droits::a_l_arret));
    // La version C# rangeait ses données dans le même dossier : elles se reprennent sur place, une fois.
    if let Some(profil) = std::env::var_os("USERPROFILE") {
        let ancien = PathBuf::from(profil).join(".Aria-Cockpit");
        appli = appli.reprendre(ancien, reprise::reprendre);
    }
    fenetre::lancer(IDENTITE, appli);
    ExitCode::SUCCESS
}

/// Lance le banc et écrit son rapport sur la sortie standard, que l'appli lit : aucun fichier n'est écrit à un chemin
/// reçu en argument, le banc pouvant tourner en administrateur.
fn banc(arguments: &[String]) -> ExitCode {
    // Le banc qui reste ouvert pour l'assistant : une fenêtre, des passes demandées une à une.
    if arguments == ["--serveur"] {
        return match aria_banc::serveur::servir() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let rapport = aria_banc::passe::executer(arguments);
    let ecrit = serde_json::to_string(&rapport)
        .ok()
        .is_some_and(|texte| writeln!(std::io::stdout(), "{texte}").is_ok());
    match rapport.statut.as_str() {
        aria_banc::passe::TERMINE if ecrit => ExitCode::SUCCESS,
        aria_banc::passe::INTERROMPU => ExitCode::from(2),
        _ => ExitCode::FAILURE,
    }
}
