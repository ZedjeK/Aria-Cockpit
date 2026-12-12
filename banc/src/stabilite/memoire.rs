//! Le test de la mémoire vidéo : chaque mot reçoit une valeur calculée à partir de son adresse et de la passe, puis
//! la carte relit tout, recalcule et compte elle-même les écarts. Une passe sur deux va dans un ordre mélangé (sauts
//! de ligne, comme l'inférence d'un LLM), l'autre dans l'ordre (bande passante maximale).

// Tout ce module enregistre des commandes Direct3D 12 : l'exception `unsafe` vaut pour lui entier.
#![allow(unsafe_code)]

use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;

use crate::appareil::{Resultat, transition};
use crate::stabilite::materiel::{Compteurs, Materiel, Voie, adresse, cases};
use crate::stabilite::verdict::{MotFaux, PasseMemoire};

pub(crate) const OCTETS_PAR_BLOC: u64 = 256 * 1024 * 1024;
/// Groupes de 16 octets d'un bloc : 2^24.
const MORCEAUX: u32 = (OCTETS_PAR_BLOC / 16) as u32;
/// 4 millions de fils, qui traitent chacun 4 groupes de 16 octets.
const GROUPES: u32 = 16384;
const PAS: u32 = GROUPES * 256;
/// Impair : la multiplication est une permutation de l'ordre d'accès.
const MULTIPLICATEUR: u32 = 0x9E37_79B1;

/// La graine d'une passe : les valeurs changent à chaque fois.
pub(crate) fn graine(passe: u32) -> u32 {
    passe.wrapping_mul(0x632B_E5AB).wrapping_add(0x0123_4567)
}

/// La mémoire testée et ses compteurs.
pub(crate) struct Zone {
    blocs: Vec<ID3D12Resource>,
    compteurs: Compteurs,
}

impl Zone {
    pub(crate) fn nouvelle(materiel: &Materiel, blocs: u32) -> Resultat<Self> {
        Ok(Self {
            blocs: (0..blocs)
                .map(|_| materiel.tampon(OCTETS_PAR_BLOC))
                .collect::<Resultat<_>>()?,
            compteurs: Compteurs::nouveaux(materiel)?,
        })
    }

    pub(crate) fn octets(&self) -> u64 {
        self.blocs.len() as u64 * OCTETS_PAR_BLOC
    }

    /// Passe le shader `calcul` sur tous les blocs, dans la liste ouverte.
    fn parcourir(
        &self,
        liste: &ID3D12GraphicsCommandList,
        calcul: &ID3D12PipelineState,
        graine: u32,
        melange: bool,
    ) {
        for bloc in &self.blocs {
            // Les tampons repassent seuls à l'état COMMON à la fin de chaque exécution.
            transition(
                liste,
                bloc,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
        }
        self.compteurs.brancher(liste);
        // SAFETY : pipeline valide.
        unsafe { liste.SetPipelineState(calcul) };
        for (rang, bloc) in (0_u32..).zip(&self.blocs) {
            let constantes: [u32; 8] = [
                rang * MORCEAUX,
                MORCEAUX,
                graine,
                u32::from(melange),
                PAS,
                MULTIPLICATEUR,
                0,
                0,
            ];
            // SAFETY : la signature a un tampon en 0 et 8 constantes en 2 ; `constantes` vit pendant l'appel.
            unsafe {
                liste.SetComputeRootUnorderedAccessView(0, adresse(bloc));
                liste.SetComputeRoot32BitConstants(2, 8, constantes.as_ptr().cast(), 0);
                liste.Dispatch(GROUPES, 1, 1);
            }
        }
    }

    /// Écrit les valeurs de la passe ; avec `fausser`, les 64 premiers mots sont ensuite remis à zéro.
    pub(crate) fn remplir(
        &self,
        materiel: &Materiel,
        voie: &mut Voie,
        graine: u32,
        melange: bool,
        fausser: bool,
    ) -> Resultat<()> {
        let liste = voie.commencer(materiel)?;
        self.parcourir(&liste, &materiel.remplir, graine, melange);
        if fausser && let Some(premier) = self.blocs.first() {
            self.compteurs.fausser(&liste, premier);
        }
        voie.executer(materiel)
    }

    /// Relit tout et rend les compteurs : mots faux, bits faux, cases relevées.
    pub(crate) fn relire(
        &self,
        materiel: &Materiel,
        voie: &mut Voie,
        graine: u32,
        melange: bool,
    ) -> Resultat<[u32; 64]> {
        let liste = voie.commencer(materiel)?;
        self.parcourir(&liste, &materiel.verifier, graine, melange);
        self.compteurs.rapatrier(&liste);
        voie.executer(materiel)?;
        self.compteurs.lire()
    }
}

/// Ce que les relectures ont trouvé.
#[derive(Default)]
pub(crate) struct Fautes {
    pub(crate) mots: u64,
    pub(crate) bits: u64,
    pub(crate) premiers: Vec<MotFaux>,
}

impl Fautes {
    /// Ajoute les compteurs d'une relecture et rend ses mots faux.
    pub(crate) fn ajouter(&mut self, compteurs: &[u32]) -> u64 {
        let [mots, bits, releves] = [0, 1, 2].map(|i| compteurs.get(i).copied().unwrap_or(0));
        self.mots += u64::from(mots);
        self.bits += u64::from(bits);
        let place = 16_usize.saturating_sub(self.premiers.len());
        self.premiers.extend(
            cases(compteurs, releves)
                .take(place)
                .map(|(numero, attendu, relu)| MotFaux::nouveau(numero.into(), attendu, relu)),
        );
        u64::from(mots)
    }
}

/// Ce que le test de la mémoire a donné.
#[derive(Default)]
pub(crate) struct BilanMemoire {
    pub(crate) passes: Vec<PasseMemoire>,
    pub(crate) fautes: Fautes,
    pub(crate) octets: u64,
}

/// Écrit et relit toute la mémoire tant que `continuer` le dit. `bilan` garde ce qui a été fait si la carte lâche.
pub(crate) fn eprouver(
    materiel: &Materiel,
    bilan: &mut BilanMemoire,
    blocs: u32,
    fausser: bool,
    continuer: &mut dyn FnMut() -> bool,
) -> Resultat<()> {
    let mut voie = Voie::nouvelle(materiel, D3D12_COMMAND_LIST_TYPE_DIRECT)?;
    let zone = Zone::nouvelle(materiel, blocs)?;
    bilan.octets = zone.octets();
    let gigaoctets = zone.octets() as f64 / 1e9;
    let mut passe = 0_u32;
    while continuer() {
        let melange = passe % 2 == 1;
        let depart = Instant::now();
        zone.remplir(materiel, &mut voie, graine(passe), melange, fausser && passe == 0)?;
        let ecriture = depart.elapsed().as_secs_f64();
        let depart = Instant::now();
        let compteurs = zone.relire(materiel, &mut voie, graine(passe), melange)?;
        let lecture = depart.elapsed().as_secs_f64();
        bilan.fautes.ajouter(&compteurs);
        let debit = |secondes: f64| (gigaoctets / secondes.max(1e-6) * 10.0).round() / 10.0;
        bilan.passes.push(PasseMemoire {
            melange,
            ecriture_go_s: debit(ecriture),
            lecture_go_s: debit(lecture),
        });
        passe += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_compteurs_d_une_relecture_s_additionnent() {
        let mut compteurs = [0_u32; 64];
        compteurs[..3].copy_from_slice(&[64, 900, 16]);
        compteurs[4..7].copy_from_slice(&[5, 0xAB, 0]);
        let mut fautes = Fautes::default();
        assert_eq!(fautes.ajouter(&compteurs), 64);
        assert_eq!(fautes.ajouter(&compteurs), 64);
        assert_eq!((fautes.mots, fautes.bits), (128, 1800));
        assert_eq!(fautes.premiers.len(), 16);
        assert_eq!(fautes.premiers[0].attendu, "0x000000AB");
    }
}
