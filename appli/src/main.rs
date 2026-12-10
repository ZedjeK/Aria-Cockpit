//! Aria Cockpit : l'exe Windows. Le socle (crate aria-coeur, fonction `fenetre`) prépare le dossier de données,
//! propose l'installation, ouvre la fenêtre Tauri et tient tout le contrat ; l'appli lui donne son identité et ses
//! propres commandes, listées dans build.rs.

// Pas de console derrière la fenêtre, sauf en débogage.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commandes;
mod disque;
mod reprise;

use std::path::PathBuf;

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
const MENU_ICONE: &[EntreeMenu] = &[EntreeMenu::aller_a("accueil", "Accueil")];

// L'état de l'icône de notification, lui, vient de l'appli : à chaque changement de son métier (un service démarre,
// s'arrête, demande attention), elle appelle `fenetre::icone::changer`. Sans cet appel, l'icône reste délavée sur
// « Rien d'actif », même quand l'appli travaille.

fn main() {
    // « En permanence » : registre de la machine, services, pilote NVIDIA, tâches planifiées (docs/FICHE.md).
    let mut appli = Appli::new(
        tauri::generate_context!(),
        tauri::generate_handler![commandes::mesurer_disque, commandes::essayer_tache_longue],
    )
    .menu_icone(MENU_ICONE)
    .elevee_en_permanence();
    // La version C# rangeait ses données dans le même dossier : elles se reprennent sur place, une fois.
    if let Some(profil) = std::env::var_os("USERPROFILE") {
        let ancien = PathBuf::from(profil).join(".Aria-Cockpit");
        appli = appli.reprendre(ancien, reprise::reprendre);
    }
    fenetre::lancer(IDENTITE, appli);
}
