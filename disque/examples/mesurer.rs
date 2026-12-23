//! Mesure une analyse, sans l'appli : `cargo run --release -p aria-disque --example mesurer -- <dossier>`, ou sans
//! dossier pour tous les disques. Lecture seule. Le premier passage est le plus lent : Windows garde ensuite les dossiers
//! en mémoire.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use aria_disque::analyse::{Cible, Compteurs, analyser};
use aria_disque::arbre::RACINE;
use aria_disque::filtre::Filtre;
use aria_disque::volumes::lister;

fn main() {
    let utf16 = |t: &str| t.encode_utf16().collect::<Vec<u16>>();
    let nom = utf16("Ce PC");
    let racines: Vec<Vec<u16>> = lister().iter().map(|d| utf16(&d.chemin)).collect();
    let dossier = std::env::args().nth(1).map(|d| utf16(&d));
    let cible = match &dossier {
        Some(d) => Cible::Dossier(d),
        None => Cible::Disques {
            nom: &nom,
            racines: &racines,
        },
    };
    let debut = Instant::now();
    let (arbre, _releve) = analyser(
        cible,
        &Filtre::default(),
        &Compteurs::default(),
        &AtomicBool::new(false),
    );
    let duree = debut.elapsed();
    if let Some(r) = arbre.ligne(RACINE) {
        println!(
            "{} octets, {} octets sur le disque, {} fichiers, {} dossiers, {} illisibles, {} liens, {} ms, {} octets de mémoire",
            r.taille,
            r.place,
            r.fichiers,
            r.dossiers,
            r.illisibles,
            r.liens,
            duree.as_millis(),
            arbre.memoire(),
        );
    }
}
