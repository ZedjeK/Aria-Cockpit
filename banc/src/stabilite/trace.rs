//! Ce que la carte a fait pendant le test des transitions : états de performance traversés, plages de fréquence,
//! nombre de changements. C'est la preuve que le test l'a bien fait bouger : sans elle, il ne dirait rien.

use std::collections::BTreeSet;

/// Plus haut numéro d'état de performance valide (P0 à P15) ; NVML en donne 32 quand il ne sait pas.
const DERNIER_ETAT: u32 = 15;

#[derive(Debug, Default)]
pub struct Trace {
    etats: BTreeSet<u32>,
    dernier: Option<(u32, u32)>,
    changements: u32,
    coeur: Option<(u32, u32)>,
    memoire: Option<(u32, u32)>,
}

fn elargir(plage: &mut Option<(u32, u32)>, valeur: u32) {
    let (bas, haut) = plage.unwrap_or((valeur, valeur));
    *plage = Some((bas.min(valeur), haut.max(valeur)));
}

impl Trace {
    /// Un relevé : état de performance, fréquences du cœur et de la mémoire en MHz. Un état inconnu est ignoré.
    pub fn ajouter(&mut self, etat: u32, coeur_mhz: u32, memoire_mhz: u32) {
        if etat > DERNIER_ETAT {
            return;
        }
        self.etats.insert(etat);
        elargir(&mut self.coeur, coeur_mhz);
        elargir(&mut self.memoire, memoire_mhz);
        // Le cœur varie sans cesse : seuls l'état et la fréquence mémoire comptent comme un changement.
        if self.dernier.is_some_and(|d| d != (etat, memoire_mhz)) {
            self.changements += 1;
        }
        self.dernier = Some((etat, memoire_mhz));
    }

    #[must_use]
    pub fn changements(&self) -> u32 {
        self.changements
    }

    /// « P2 », « P3 »… dans l'ordre.
    #[must_use]
    pub fn etats(&self) -> Vec<String> {
        self.etats.iter().map(|e| format!("P{e}")).collect()
    }

    #[must_use]
    pub fn plage_coeur(&self) -> Option<String> {
        self.coeur.map(|(bas, haut)| format!("{bas}-{haut}"))
    }

    #[must_use]
    pub fn plage_memoire(&self) -> Option<String> {
        self.memoire.map(|(bas, haut)| format!("{bas}-{haut}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_changement_d_etat_ou_de_frequence_memoire_compte() {
        let mut trace = Trace::default();
        trace.ajouter(2, 2610, 11376);
        trace.ajouter(2, 2610, 11376);
        trace.ajouter(2, 1260, 11376);
        trace.ajouter(3, 1260, 5001);
        trace.ajouter(3, 915, 810);
        trace.ajouter(8, 210, 405);
        assert_eq!(trace.changements(), 3);
        assert_eq!(trace.etats(), ["P2", "P3", "P8"]);
        assert_eq!(trace.plage_coeur().as_deref(), Some("210-2610"));
        assert_eq!(trace.plage_memoire().as_deref(), Some("405-11376"));
    }

    #[test]
    fn un_etat_inconnu_est_ignore() {
        let mut trace = Trace::default();
        trace.ajouter(32, 2700, 11376);
        assert!(trace.etats().is_empty());
        assert_eq!(trace.plage_coeur(), None);
        assert_eq!(trace.changements(), 0);
    }
}
