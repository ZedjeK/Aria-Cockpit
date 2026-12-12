//! L'exe tourne en administrateur : une bibliothèque posée à côté de lui ne doit pas être chargée (voir build.rs).

#![cfg(all(windows, target_env = "msvc"))]

use std::fs;
use std::process::Command;

use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};

#[test]
fn une_fausse_dll_a_cote_de_l_exe_n_est_pas_chargee() {
    // Si la défense tombait, Windows ne doit pas ouvrir une boîte de dialogue au milieu des tests.
    // SAFETY : réglage du processus de test, hérité par l'exe lancé.
    #[allow(unsafe_code)]
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS)
    };
    let dossier = tempfile::tempdir().unwrap();
    let copie = dossier.path().join("essai.exe");
    fs::copy(env!("CARGO_BIN_EXE_aria-appli"), &copie).unwrap();
    // Des bibliothèques importées par l'exe et que Windows ne protège pas de lui-même.
    for nom in ["dxgi.dll", "d3d12.dll", "pdh.dll", "version.dll", "powrprof.dll"] {
        fs::write(dossier.path().join(nom), b"pas une dll").unwrap();
    }
    // Une option refusée : l'exe démarre, répond, et n'ouvre aucune fenêtre.
    let sortie = Command::new(&copie)
        .args(["--banc", "--inconnue"])
        .output()
        .unwrap();
    let rapport = String::from_utf8_lossy(&sortie.stdout);
    assert!(
        rapport.contains("Aria-Bench"),
        "l'exe n'a pas démarré (code {:?}) : une fausse DLL a été prise",
        sortie.status.code()
    );
}
