//! L'inventaire de la machine. Chaque partie est isolée : si une détection échoue, un avertissement est noté et le
//! reste continue.

pub(crate) mod charge;
mod ecrans;
mod jeux;
mod materiel;
mod mises_a_jour;
mod peripheriques;
mod registre;
mod stockage;
mod systeme;
mod wmi;

use std::thread::{Scope, ScopedJoinHandle};

pub use systeme::{
    donnees_communes, donnees_locales, dossier_windows, profil_utilisateur, programmes, sur_batterie,
    system32,
};

use crate::profil::{Constructeur, GenreMachine, Profil, Protections};

/// Note l'échec d'une partie et garde sa valeur vide.
fn ou_vide<T: Default>(resultat: Result<T, String>, partie: &str, avertissements: &mut Vec<String>) -> T {
    resultat.unwrap_or_else(|e| {
        avertissements.push(format!("Détection {partie} impossible : {e}"));
        T::default()
    })
}

/// Lance une partie de l'inventaire sur un fil à elle : COM s'y initialise sans gêner les autres, et les requêtes
/// lentes de WMI ne s'attendent pas les unes les autres.
fn sur_un_fil<'a, T: Send + 'a>(
    fils: &'a Scope<'a, '_>,
    partie: impl FnOnce(&mut Vec<String>) -> T + Send + 'a,
) -> ScopedJoinHandle<'a, (T, Vec<String>)> {
    fils.spawn(move || {
        let mut avis = Vec::new();
        let resultat = partie(&mut avis);
        (resultat, avis)
    })
}

/// Reprend le résultat d'un fil et ses avertissements.
fn reprendre<T>(fil: ScopedJoinHandle<'_, (T, Vec<String>)>, avis: &mut Vec<String>) -> Result<T, String> {
    let (resultat, les_siens) = fil
        .join()
        .map_err(|_| "La détection du matériel s'est arrêtée de façon inattendue.".to_owned())?;
    avis.extend(les_siens);
    Ok(resultat)
}

/// Windows en une ligne (« Windows 11 Pro 25H2, build 26300 »), pour un rapport à partager : rien d'identifiant.
#[must_use]
pub fn windows_en_une_ligne() -> String {
    match systeme::windows() {
        Ok(w) => {
            let version = if w.version_affichee.is_empty() {
                String::new()
            } else {
                format!(" {}", w.version_affichee)
            };
            format!("{}{version}, build {}", w.nom, w.build)
        }
        Err(_) => "Windows (version illisible)".to_owned(),
    }
}

/// Photographie le PC.
///
/// # Errors
/// Une partie de la détection s'est arrêtée de façon inattendue.
pub fn collecter() -> Result<Profil, String> {
    std::thread::scope(|fils| {
        let windows = sur_un_fil(fils, |avis| {
            let machine = ou_vide(systeme::machine(), "du type de machine", avis);
            let batterie = machine.batterie.then(systeme::batterie).flatten();
            // La limite de charge n'a de sens que sur un portable, chez un fabricant qui l'expose.
            let limite = (machine.genre == GenreMachine::Portable)
                .then(|| crate::charge::fabricant(&machine.fabricant))
                .flatten()
                .and_then(charge::lire);
            (
                ou_vide(systeme::windows(), "du système", avis),
                machine,
                (batterie, limite),
                systeme::micrologiciel(avis),
                systeme::etat(),
                systeme::protections(),
            )
        });
        let materiel = sur_un_fil(fils, |avis| {
            let cartes = ou_vide(materiel::cartes_graphiques(), "des cartes graphiques", avis);
            let nvidia = cartes.iter().any(|c| c.constructeur == Constructeur::Nvidia);
            let lien = nvidia.then(|| materiel::lien_nvidia(avis)).flatten();
            (
                ou_vide(materiel::carte_mere(), "de la carte mère", avis),
                ou_vide(materiel::processeur(), "du processeur", avis),
                cartes,
                lien,
                ou_vide(materiel::memoire(), "de la mémoire", avis),
            )
        });
        let stockage = sur_un_fil(fils, |avis| {
            let disques = ou_vide(stockage::disques(), "du stockage", avis);
            (disques, ecrans::lire(avis))
        });
        let historique = sur_un_fil(fils, mises_a_jour::lire);
        let au_demarrage = sur_un_fil(fils, |_| crate::demarrage::scan::lister());
        let branches = sur_un_fil(fils, |avis| {
            (
                ou_vide(peripheriques::lire(), "des périphériques", avis),
                ou_vide(peripheriques::reseau(), "du réseau", avis),
            )
        });

        let mut avis = Vec::new();
        let (systeme, machine, (batterie, limite_de_charge), micrologiciel, etat, protections) =
            reprendre(windows, &mut avis)?;
        let (carte_mere, processeur, cartes, lien_nvidia, memoire) = reprendre(materiel, &mut avis)?;
        let (disques, ecrans) = reprendre(stockage, &mut avis)?;
        let (peripheriques, reseau) = reprendre(branches, &mut avis)?;
        let correctifs = reprendre(historique, &mut avis)?;
        let demarrage = reprendre(au_demarrage, &mut avis)?;
        // Après les écrans : le pilote répond pour ceux qu'il pilote.
        let pilote_nvidia = cartes
            .iter()
            .any(|c| c.constructeur == Constructeur::Nvidia)
            .then(|| crate::nvapi::analyser(&ecrans));
        let puissance_gpu = pilote_nvidia
            .is_some()
            .then(crate::carte_gpu::Carte::ouvrir)
            .flatten()
            .and_then(|c| c.limites())
            .filter(|l| l.puissance_reglable)
            .and_then(|l| {
                Some((
                    crate::carte_gpu::Carte::ouvrir()?.puissance()?,
                    l.puissance_usine_mw,
                ))
            });
        let jeux = jeux::bibliotheques(&etat.disque_systeme, &disques);
        let espace_systeme = jeux::espace(&etat.disque_systeme);
        let protections = Protections {
            correctifs,
            ..protections
        };
        Ok(Profil {
            systeme,
            machine,
            carte_mere,
            micrologiciel,
            processeur,
            cartes,
            lien_nvidia,
            memoire,
            disques,
            ecrans,
            peripheriques,
            reseau,
            etat,
            protections,
            batterie,
            limite_de_charge,
            // Posé par l'appelant, qui sait s'il a les droits.
            limite_a_lire: None,
            pilote_nvidia,
            puissance_gpu,
            jeux,
            demarrage,
            espace_systeme,
            avertissements: avis,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sur la vraie machine : `cargo test -p aria-pc -- --ignored --nocapture`.
    #[test]
    #[ignore = "lit le matériel de ce PC"]
    fn l_inventaire_de_ce_pc() {
        let depart = std::time::Instant::now();
        let profil = collecter().unwrap();
        println!("{}", serde_json::to_string_pretty(&profil).unwrap());
        let guide = crate::diagnostic::bios::Guide::pour(&profil.carte_mere.fabricant, &mut Vec::new());
        for rubrique in crate::resume::rubriques(&profil, &guide) {
            println!(
                "{} : {} {:?}",
                rubrique.titre, rubrique.principal, rubrique.details
            );
        }
        for constat in crate::diagnostic::diagnostiquer(&profil, &guide, crate::diagnostic::aujourd_hui()) {
            println!("[{:?}] {} : {}", constat.gravite, constat.titre, constat.detail);
        }
        println!("en {:?}", depart.elapsed());
        assert!(!profil.processeur.nom.is_empty());
        assert!(!profil.memoire.is_empty());
    }
}
