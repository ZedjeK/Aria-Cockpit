//! La recherche du meilleur palier, du grossier vers le fin : grands pas tant que ça tient, puis pas moyens à partir du
//! dernier palier stable, puis un seul palier d'affinage. Aucun palier ne dépasse un palier déjà jugé instable, ni les
//! bornes d'Aria et de la carte.

use aria_pc::reglage_gpu::{DECALAGE_COEUR_MAX, EtatGpu, Limites};

use super::mesure::{ACTIF_MIN, Statistiques};

pub const PAS_MEMOIRE: i32 = 250;
pub const MEMOIRE_MAX: i32 = 1000;
/// Le cran des fréquences NVIDIA.
pub const CRAN: i32 = 15;
/// La limite de puissance la plus basse qu'Économie propose, en part de la valeur d'usine.
const PLANCHER_DE_PUISSANCE: f64 = 0.60;
/// Le plafond le plus bas qu'Économie propose, en part de celui d'Équilibre.
const PLANCHER_DE_PLAFOND: f64 = 0.85;

/// L'objectif de l'assistant. Équilibre passe en premier : son résultat sert de base aux autres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objectif {
    /// Undervolt : plafond à la fréquence tenue en jeu, décalage croissant. Mêmes FPS, moins de watts.
    Equilibre,
    /// À partir d'Équilibre : plafond (ou puissance) plus bas, tant que la perte reste acceptable.
    Economie,
    /// Puissance au maximum, sans plafond, décalage croissant.
    Performance,
    /// Facultatif : décalage mémoire croissant.
    Memoire,
}

/// Ce qu'un palier fait bouger, mesuré en « distance » depuis le départ.
#[derive(Debug, Clone, Copy)]
enum Levier {
    Coeur,
    Plafond(u32),
    Puissance(u32),
    Memoire,
}

#[derive(Debug, Clone)]
pub struct Recherche {
    pub objectif: Objectif,
    levier: Levier,
    depart: EtatGpu,
    pas: Vec<i32>,
    maximum: i32,
    recul: i32,
    /// Recul d'un cran même sans palier instable : un réglage tenu quelques minutes peut lâcher au bout d'une heure.
    toujours_reculer: bool,
    stable: i32,
    echec: Option<i32>,
    candidat: i32,
    etape: usize,
    finie: bool,
    essayes: u32,
}

/// Arrondi à 5 W, jamais sous 5 W.
fn a_cinq_watts(milliwatts: f64) -> i32 {
    ((milliwatts / 5000.0).round_ties_even() as i32 * 5000).max(5000)
}

fn au_cran(mhz: f64, au_dessus: bool) -> i32 {
    let crans = mhz / f64::from(CRAN);
    let crans = if au_dessus { crans.ceil() } else { crans.floor() };
    crans as i32 * CRAN
}

fn signe(valeur: u32) -> i32 {
    i32::try_from(valeur).unwrap_or(i32::MAX)
}

impl Recherche {
    #[allow(clippy::too_many_arguments)]
    fn nouvelle(
        objectif: Objectif,
        levier: Levier,
        depart: EtatGpu,
        pas: Vec<i32>,
        maximum: i32,
        recul: i32,
        toujours_reculer: bool,
        premier: i32,
    ) -> Self {
        let mut recherche = Self {
            objectif,
            levier,
            depart,
            pas,
            maximum: maximum.max(0),
            recul,
            toujours_reculer,
            stable: 0,
            echec: None,
            candidat: 0,
            etape: 0,
            finie: false,
            essayes: 0,
        };
        recherche.avancer();
        if premier > 0 && !recherche.finie {
            recherche.candidat = premier.min(recherche.maximum);
        }
        recherche
    }

    fn en(&self, distance: i32) -> EtatGpu {
        let moins = |base: u32| base.saturating_sub(u32::try_from(distance).unwrap_or(0));
        match self.levier {
            Levier::Coeur => EtatGpu {
                decalage_coeur: self.depart.decalage_coeur.saturating_add(distance),
                ..self.depart
            },
            Levier::Memoire => EtatGpu {
                decalage_memoire: self.depart.decalage_memoire.saturating_add(distance),
                ..self.depart
            },
            Levier::Plafond(base) => EtatGpu {
                plafond_mhz: moins(base),
                ..self.depart
            },
            Levier::Puissance(base) => EtatGpu {
                puissance_mw: moins(base),
                ..self.depart
            },
        }
    }

    /// Le palier à essayer (sans objet si la recherche est finie).
    #[must_use]
    pub fn courant(&self) -> EtatGpu {
        self.en(self.candidat)
    }

    /// Le dernier palier jugé stable ; le départ tant qu'aucun n'a tenu.
    #[must_use]
    pub fn dernier_stable(&self) -> EtatGpu {
        self.en(self.stable)
    }

    /// Le résultat à garder : le dernier stable, reculé d'un cran s'il touchait un palier instable.
    #[must_use]
    pub fn sur(&self) -> EtatGpu {
        if self.recul > 0 && (self.echec.is_some() || self.toujours_reculer) {
            self.en((self.stable - self.recul).max(0))
        } else {
            self.dernier_stable()
        }
    }

    #[must_use]
    pub fn finie(&self) -> bool {
        self.finie
    }

    /// Un palier a été jugé instable.
    #[must_use]
    pub fn a_bute(&self) -> bool {
        self.echec.is_some()
    }

    #[must_use]
    pub fn essayes(&self) -> u32 {
        self.essayes
    }

    #[must_use]
    pub fn nom_de_l_etape(&self) -> &'static str {
        match self.etape {
            0 => "GRANDS PAS",
            1 => "PAS MOYENS",
            _ => "AFFINAGE",
        }
    }

    /// Le verdict du palier en cours : stable (on continue) ou non (on affine depuis le dernier stable).
    pub fn juger(&mut self, stable: bool) {
        if self.finie {
            return;
        }
        self.essayes += 1;
        // L'affinage ne compte qu'un palier : quel que soit son verdict, la recherche s'arrête après lui.
        let affinage = self.pas.len() > 1 && self.etape == self.pas.len() - 1;
        if stable {
            self.stable = self.candidat;
        } else {
            self.echec = Some(self.candidat);
            self.etape += 1;
        }
        if affinage || self.etape >= self.pas.len() {
            self.finie = true;
        } else {
            self.avancer();
        }
    }

    fn avancer(&mut self) {
        while let Some(pas) = self.pas.get(self.etape).copied() {
            let candidat = self.stable.saturating_add(pas).min(self.maximum);
            // Borne atteinte : rien de plus à essayer.
            if candidat <= self.stable {
                break;
            }
            if self.echec.is_none_or(|e| candidat < e) {
                self.candidat = candidat;
                return;
            }
            // Le pas dépasserait un palier déjà instable : on passe au pas plus fin.
            self.etape += 1;
        }
        self.finie = true;
    }

    fn coeur(objectif: Objectif, depart: EtatGpu, limites: &Limites, pas: [i32; 3]) -> Self {
        let maximum = DECALAGE_COEUR_MAX
            .min(limites.coeur_max)
            .saturating_sub(depart.decalage_coeur);
        Self::nouvelle(
            objectif,
            Levier::Coeur,
            depart,
            pas.to_vec(),
            maximum,
            CRAN,
            true,
            0,
        )
    }

    /// Équilibre : plafond fixe (zéro : aucun), décalage croissant par pas de 100, 30 puis 15 MHz.
    #[must_use]
    pub fn equilibre(depart: EtatGpu, limites: &Limites, plafond: u32) -> Self {
        let depart = EtatGpu {
            plafond_mhz: plafond,
            ..depart
        };
        Self::coeur(Objectif::Equilibre, depart, limites, [100, 30, CRAN])
    }

    /// Équilibre sans plafond (Maxwell, Pascal) : puissance calée sur la consommation mesurée, puis décalage croissant.
    #[must_use]
    pub fn equilibre_par_puissance(depart: EtatGpu, limites: &Limites, milliwatts: u32) -> Self {
        let depart = EtatGpu {
            plafond_mhz: 0,
            puissance_mw: milliwatts,
            ..depart
        };
        Self::coeur(Objectif::Equilibre, depart, limites, [100, 30, CRAN])
    }

    /// Économie : le plafond d'Équilibre baisse d'environ 5 %, puis 2,5 %, puis 15 MHz, jamais sous 85 %. « Stable »
    /// veut dire ici : perte jugée acceptable.
    #[must_use]
    pub fn economie(equilibre: EtatGpu, limites: &Limites) -> Self {
        if equilibre.plafond_mhz == 0 || !limites.plafond_possible {
            return Self::economie_par_puissance(equilibre, limites, None);
        }
        let plafond = f64::from(equilibre.plafond_mhz);
        let plancher =
            (signe(limites.frequence_min) + CRAN).max(au_cran(plafond * PLANCHER_DE_PLAFOND, true));
        let pas = vec![
            CRAN.max(au_cran(plafond * 0.05, false)),
            CRAN.max(au_cran(plafond * 0.025, false)),
            CRAN,
        ];
        Self::nouvelle(
            Objectif::Economie,
            Levier::Plafond(equilibre.plafond_mhz),
            equilibre,
            pas,
            signe(equilibre.plafond_mhz) - plancher,
            0,
            false,
            0,
        )
    }

    /// Économie par les watts : environ 10 %, 5 %, puis 5 W de moins, jamais sous 60 %. Le premier palier se cale sur
    /// la consommation mesurée quand on la connaît.
    #[must_use]
    pub fn economie_par_puissance(depart: EtatGpu, limites: &Limites, mesure_mw: Option<f64>) -> Self {
        let usine = f64::from(limites.puissance_usine_mw);
        let maximum = if limites.puissance_reglable {
            signe(depart.puissance_mw) - plancher_de_puissance(limites)
        } else {
            0
        };
        let premier = mesure_mw.map_or(0, |m| signe(depart.puissance_mw) - a_cinq_watts(m));
        Self::nouvelle(
            Objectif::Economie,
            Levier::Puissance(depart.puissance_mw),
            depart,
            vec![a_cinq_watts(usine * 0.10), a_cinq_watts(usine * 0.05), 5000],
            maximum,
            0,
            false,
            premier,
        )
    }

    /// Performance : depuis la courbe d'usine à puissance maximale, décalage croissant par pas de 60, 30 puis 15 MHz.
    /// Le décalage d'Équilibre ne sert pas de départ : le plafond ne l'a éprouvé qu'en bas de la courbe.
    #[must_use]
    pub fn performance(equilibre: EtatGpu, limites: &Limites) -> Self {
        Self::coeur(
            Objectif::Performance,
            depart_de_performance(equilibre, limites),
            limites,
            [60, 30, CRAN],
        )
    }

    /// Mémoire par paliers de 250 MHz jusqu'à +1000 ; le résultat garde toujours un cran de marge.
    #[must_use]
    pub fn memoire(depart: EtatGpu, limites: &Limites) -> Self {
        let maximum = MEMOIRE_MAX
            .min(limites.memoire_max)
            .saturating_sub(depart.decalage_memoire);
        Self::nouvelle(
            Objectif::Memoire,
            Levier::Memoire,
            depart,
            vec![PAS_MEMOIRE],
            maximum,
            PAS_MEMOIRE,
            true,
            0,
        )
    }
}

/// La limite de puissance la plus basse qu'Économie propose.
#[must_use]
pub fn plancher_de_puissance(limites: &Limites) -> i32 {
    signe(limites.puissance_min_mw).max(a_cinq_watts(
        f64::from(limites.puissance_usine_mw) * PLANCHER_DE_PUISSANCE,
    ))
}

/// Le départ de Performance : courbe d'usine (la mémoire d'Équilibre est gardée), sans plafond, puissance au maximum.
#[must_use]
pub fn depart_de_performance(equilibre: EtatGpu, limites: &Limites) -> EtatGpu {
    EtatGpu {
        plafond_mhz: 0,
        decalage_coeur: 0,
        puissance_mw: if limites.puissance_reglable {
            limites.puissance_max_mw
        } else {
            equilibre.puissance_mw
        },
        ..equilibre
    }
}

/// Le plafond d'Équilibre : la fréquence haute tenue en jeu (90e centile), au cran inférieur.
#[must_use]
pub fn plafond_d_equilibre(depart: &Statistiques, limites: &Limites) -> Option<u32> {
    if !limites.plafond_possible || depart.secondes_actives < ACTIF_MIN || depart.frequence_tenue() <= 0.0 {
        return None;
    }
    let plafond = u32::try_from(au_cran(depart.frequence_tenue(), false)).ok()?;
    (plafond > limites.frequence_min).then(|| plafond.min(limites.frequence_max))
}

/// La puissance d'Équilibre sur les cartes sans plafond : la consommation mesurée, à 5 W près, dans la plage.
#[must_use]
pub fn puissance_d_equilibre(depart: &Statistiques, limites: &Limites) -> Option<u32> {
    let watts = depart.puissance_moyenne?;
    if !limites.puissance_reglable || depart.secondes_actives < ACTIF_MIN {
        return None;
    }
    let mw = (watts / 5.0).round_ties_even() as u32 * 5000;
    Some(mw.clamp(limites.puissance_min_mw, limites.puissance_max_mw))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limites() -> Limites {
        Limites {
            puissance_min_mw: 150_000,
            puissance_max_mw: 370_000,
            puissance_usine_mw: 320_000,
            frequence_min: 210,
            frequence_max: 3105,
            coeur_min: -1000,
            coeur_max: 1000,
            memoire_min: -2000,
            memoire_max: 3000,
            plafond_possible: true,
            puissance_reglable: true,
        }
    }

    fn usine() -> EtatGpu {
        EtatGpu {
            puissance_mw: 320_000,
            ..EtatGpu::default()
        }
    }

    /// Joue la recherche : chaque palier proposé reçoit le verdict de `stable`.
    fn jouer(recherche: &mut Recherche, lu: fn(EtatGpu) -> i32, stable: impl Fn(i32) -> bool) -> Vec<i32> {
        let mut essayes = Vec::new();
        while !recherche.finie() {
            let valeur = lu(recherche.courant());
            essayes.push(valeur);
            recherche.juger(stable(valeur));
        }
        essayes
    }

    const COEUR: fn(EtatGpu) -> i32 = |e| e.decalage_coeur;
    const MEMOIRE: fn(EtatGpu) -> i32 = |e| e.decalage_memoire;

    #[test]
    fn equilibre_va_du_grossier_au_fin_et_recule_au_bord() {
        let mut recherche = Recherche::equilibre(usine(), &limites(), 2550);
        let essayes = jouer(&mut recherche, COEUR, |o| o != 300 && o != 260);
        assert_eq!(essayes, [100, 200, 300, 230, 260, 245]);
        assert_eq!(recherche.dernier_stable().decalage_coeur, 245);
        assert_eq!(recherche.sur().decalage_coeur, 230);
        assert_eq!(recherche.sur().plafond_mhz, 2550);
        assert!(recherche.a_bute());
    }

    #[test]
    fn equilibre_garde_sa_marge_meme_a_la_borne_d_aria() {
        let mut recherche = Recherche::equilibre(usine(), &limites(), 2550);
        assert_eq!(jouer(&mut recherche, COEUR, |_| true), [100, 200, 300]);
        assert!(!recherche.a_bute());
        assert_eq!(recherche.sur().decalage_coeur, 285);
    }

    #[test]
    fn performance_part_de_la_courbe_d_usine_a_puissance_maximale() {
        let equilibre = EtatGpu {
            plafond_mhz: 2550,
            decalage_coeur: 300,
            decalage_memoire: 250,
            ..usine()
        };
        let depart = depart_de_performance(equilibre, &limites());
        assert_eq!(
            (
                depart.puissance_mw,
                depart.plafond_mhz,
                depart.decalage_coeur,
                depart.decalage_memoire
            ),
            (370_000, 0, 0, 250)
        );
        let bloquee = Limites {
            puissance_reglable: false,
            ..limites()
        };
        assert_eq!(depart_de_performance(equilibre, &bloquee).puissance_mw, 320_000);

        let mut recherche = Recherche::performance(equilibre, &limites());
        let essayes = jouer(&mut recherche, COEUR, |o| o < 150);
        assert_eq!(essayes, [60, 120, 180, 150, 135]);
        assert_eq!(recherche.dernier_stable().decalage_coeur, 135);
        assert_eq!(recherche.sur().decalage_coeur, 120);
    }

    #[test]
    fn la_memoire_garde_toujours_un_cran_de_marge() {
        let depart = EtatGpu {
            plafond_mhz: 2685,
            decalage_coeur: 215,
            ..usine()
        };
        let mut recherche = Recherche::memoire(depart, &limites());
        assert_eq!(jouer(&mut recherche, MEMOIRE, |_| true), [250, 500, 750, 1000]);
        assert_eq!(recherche.sur().decalage_memoire, 750);
        let mut recherche = Recherche::memoire(depart, &limites());
        assert_eq!(jouer(&mut recherche, MEMOIRE, |o| o < 750), [250, 500, 750]);
        assert_eq!(recherche.sur().decalage_memoire, 250);
    }

    #[test]
    fn economie_baisse_le_plafond_sans_passer_sous_85_pour_cent() {
        let equilibre = EtatGpu {
            plafond_mhz: 2550,
            decalage_coeur: 230,
            ..usine()
        };
        let mut recherche = Recherche::economie(equilibre, &limites());
        let essayes = jouer(&mut recherche, |e| e.plafond_mhz as i32, |_| true);
        assert!(essayes.windows(2).all(|p| p[1] < p[0]), "{essayes:?}");
        assert_eq!(essayes.last(), Some(&2175));
        assert_eq!(recherche.sur().plafond_mhz, 2175);
    }

    #[test]
    fn economie_par_les_watts_s_arrete_a_60_pour_cent_et_part_de_la_mesure() {
        assert_eq!(plancher_de_puissance(&limites()), 190_000);
        let mut recherche = Recherche::economie_par_puissance(usine(), &limites(), Some(262_000.0));
        let watts: fn(EtatGpu) -> i32 = |e| (e.puissance_mw / 1000) as i32;
        let essayes = jouer(&mut recherche, watts, |_| true);
        assert_eq!(essayes.first(), Some(&260));
        assert_eq!(essayes.last(), Some(&190));
    }

    /// Le départ peut venir de `equilibre.json`, que n'importe quel programme du compte peut réécrire.
    #[test]
    fn un_depart_aberrant_ne_fait_pas_deborder_la_recherche() {
        for valeur in [i32::MIN, i32::MAX] {
            let depart = EtatGpu {
                decalage_coeur: valeur,
                decalage_memoire: valeur,
                ..usine()
            };
            for mut recherche in [
                Recherche::equilibre(depart, &limites(), 2550),
                Recherche::memoire(depart, &limites()),
            ] {
                jouer(&mut recherche, COEUR, |_| true);
                let _ = recherche.sur();
            }
        }
    }

    #[test]
    fn le_plafond_et_la_puissance_de_depart_demandent_une_vraie_mesure() {
        let mesure = Statistiques {
            secondes_actives: 120,
            frequence_p90: 2739.0,
            puissance_moyenne: Some(283.4),
            ..Statistiques::default()
        };
        assert_eq!(plafond_d_equilibre(&mesure, &limites()), Some(2730));
        assert_eq!(puissance_d_equilibre(&mesure, &limites()), Some(285_000));
        let courte = Statistiques {
            secondes_actives: 10,
            ..mesure
        };
        assert_eq!(plafond_d_equilibre(&courte, &limites()), None);
        assert_eq!(puissance_d_equilibre(&courte, &limites()), None);
    }
}
