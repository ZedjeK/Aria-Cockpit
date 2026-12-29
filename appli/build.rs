// Prépare la compilation Tauri : icône et version dans l'exe, et une autorisation par commande. Une commande absente
// de ces listes n'est pas appelable depuis l'interface, même si le code Rust l'expose.
//
// Les commandes du socle viennent du socle lui-même (DEP_ARIA_COEUR_COMMANDES, publiée par son build.rs) : l'appli
// ne liste que les siennes.

/// Droits administrateur « en permanence » (docs/FICHE.md, décisions 0017 et 0018) : avec, dans main.rs,
/// `fenetre::proteger_lancement();` en première ligne de `main`, `.elevee_en_permanence()` et
/// `.operations_permanentes(…)` sur l'appli. L'exe ne demande pas les droits : son interface tourne sans eux.
const ELEVEE_EN_PERMANENCE: bool = true;

/// Les commandes de l'appli (main.rs, `generate_handler!`).
const COMMANDES_APPLI: &[&str] = &[
    "analyser_pc",
    "lire_la_limite_de_charge",
    "chercher_les_mises_a_jour_applis",
    "chercher_les_mises_a_jour_windows",
    "installer_les_mises_a_jour_applis",
    "notes_de_version_d_une_appli",
    "historique_de_windows_update",
    "installer_les_mises_a_jour_windows",
    "situer_le_bios",
    "verifier_le_pilote_nvidia",
    "analyser_le_nettoyage",
    "nettoyer_le_pc",
    "disques_du_pc",
    "derniere_analyse_de_l_espace",
    "analyser_l_espace",
    "contenu_du_dossier",
    "fichiers_du_dossier",
    "montrer_dans_l_explorateur",
    "oublier_l_espace",
    "carte_du_dossier",
    "fil_du_dossier",
    "plus_gros_fichiers",
    "types_et_ages",
    "chercher_dans_l_espace",
    "chercher_les_doublons",
    "doublons_de_l_espace",
    "apercu_du_menage",
    "mettre_a_la_corbeille",
    "arreter_la_mesure",
    "commencer_l_assistant",
    "etat_de_l_assistant",
    "interruption_de_l_assistant",
    "reprendre_apres_interruption",
    "repondre_a_l_assistant",
    "tester_le_banc",
    "exporter_la_fiche",
    "mesurer_la_carte",
    "redemarrer_dans_le_bios",
    "appliquer_les_reglages",
    "creer_un_point_de_restauration",
    "examiner_la_sauvegarde",
    "lister_les_sauvegardes",
    "plan_des_reglages",
    "restaurer_la_sauvegarde",
    "appliquer_le_reglage_gpu",
    "enregistrer_un_profil_gpu",
    "enregistrer_l_equilibre_gpu",
    "etat_du_reglage_gpu",
    "oublier_le_reglage_gpu",
    "reparer_la_tache_gpu",
    "revenir_au_reglage_d_origine",
    "supprimer_un_profil_gpu",
    "appliquer_la_courbe",
    "noter_un_incident",
    "rapport_des_incidents",
    "direct_de_la_ventilation",
    "enregistrer_une_courbe",
    "etat_de_la_ventilation",
    "rendre_la_main_au_pilote",
    "supprimer_une_courbe",
];

fn main() {
    let socle = std::env::var("DEP_ARIA_COEUR_COMMANDES").unwrap_or_default();
    let mut commandes: Vec<&'static str> = socle
        .split(',')
        .filter(|c| !c.is_empty())
        .map(|c| &*c.to_owned().leak())
        .collect();
    if commandes.is_empty() {
        // Un script de build signale son échec en s'arrêtant : cargo affiche le message.
        panic!("le socle (aria-coeur) n'a pas publié ses commandes");
    }
    commandes.extend_from_slice(COMMANDES_APPLI);
    let commandes = tauri_build::AppManifest::new().commands(commandes.leak());
    let attributs = tauri_build::Attributes::new().app_manifest(commandes);
    // Le même exe sert de processus élevé : ses bibliothèques ne se cherchent que dans System32, jamais à côté de
    // lui (une fausse dxgi.dll posée dans le dossier d'un zip serait sinon chargée avec ses droits).
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // Celle-ci en entraîne une autre, que l'option ne couvre pas : elle attend que le socle ait protégé le
        // lancement d'une appli élevée (`fenetre::proteger_lancement`).
        if ELEVEE_EN_PERMANENCE {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:secur32.dll");
            println!("cargo:rustc-link-arg-bins=delayimp.lib");
        }
    }
    if let Err(erreur) = tauri_build::try_build(attributs) {
        panic!("préparation de Tauri impossible : {erreur:#}");
    }
}
