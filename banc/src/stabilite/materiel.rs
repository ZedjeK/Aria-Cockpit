//! Ce que les contrôles par shader partagent : les trois calculs (écrire, relire, brûler), des files de commandes
//! sans affichage et les compteurs d'erreurs que la carte tient elle-même.

// Tout ce module est un appel à Direct3D 12 : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui
// le rend sûr.
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

use crate::appareil::{Pendant, Resultat, description_tampon, ecrire, expliquer, reserver, transition};

/// Au-delà, la carte est considérée comme perdue.
const ATTENTE_MAX_MS: u32 = 20_000;
/// Taille d'un tampon de compteurs.
pub(crate) const OCTETS_COMPTEURS: u64 = 256;
const MOTS_COMPTEURS: usize = 64;

/// Les shaders compilés de `shaders/Vram.hlsl`.
const REMPLIR: &[u8] = include_bytes!("../../shaders/CSFill.cso");
const VERIFIER: &[u8] = include_bytes!("../../shaders/CSVerify.cso");
const BRULER: &[u8] = include_bytes!("../../shaders/CSBurn.cso");

pub(crate) struct Materiel {
    pub(crate) device: ID3D12Device,
    racine: ID3D12RootSignature,
    pub(crate) remplir: ID3D12PipelineState,
    pub(crate) verifier: ID3D12PipelineState,
    pub(crate) bruler: ID3D12PipelineState,
}

impl Materiel {
    pub(crate) fn nouveau(device: ID3D12Device) -> Resultat<Self> {
        // La signature racine est écrite dans le shader : deux tampons bruts (u0, u1) et 8 constantes (b0).
        // SAFETY : shader embarqué dans l'exe.
        let racine: ID3D12RootSignature =
            unsafe { device.CreateRootSignature(0, REMPLIR) }.pendant("la préparation des shaders")?;
        let pipeline = |code: &[u8]| -> Resultat<ID3D12PipelineState> {
            let description = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY : la description emprunte la signature sans prendre de référence ; elle ne lui survit pas.
                pRootSignature: unsafe { std::mem::transmute_copy(&racine) },
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            };
            // SAFETY : description complète ; signature et code vivent pendant l'appel.
            unsafe { device.CreateComputePipelineState(&description) }.pendant("la préparation des shaders")
        };
        let (remplir, verifier, bruler) = (pipeline(REMPLIR)?, pipeline(VERIFIER)?, pipeline(BRULER)?);
        Ok(Self {
            device,
            racine,
            remplir,
            verifier,
            bruler,
        })
    }

    /// Un tampon en mémoire vidéo que les shaders peuvent écrire.
    pub(crate) fn tampon(&self, octets: u64) -> Resultat<ID3D12Resource> {
        let description = D3D12_RESOURCE_DESC {
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..description_tampon(octets)
        };
        reserver(
            &self.device,
            D3D12_HEAP_TYPE_DEFAULT,
            &description,
            D3D12_RESOURCE_STATE_COMMON,
            None,
        )
    }

    /// Ajoute la raison que Windows donne quand la carte a été retirée.
    fn avec_raison(&self, message: String) -> String {
        // SAFETY : lecture de l'état du périphérique.
        match unsafe { self.device.GetDeviceRemovedReason() } {
            Ok(()) => message,
            Err(e) => format!("{message} Raison donnée par Windows : {}.", expliquer(e.code().0)),
        }
    }
}

/// L'adresse d'un tampon pour la carte.
pub(crate) fn adresse(tampon: &ID3D12Resource) -> u64 {
    // SAFETY : lecture sur un tampon valide.
    unsafe { tampon.GetGPUVirtualAddress() }
}

/// Une file de commandes à part, avec sa liste et sa synchronisation.
pub(crate) struct Voie {
    file: ID3D12CommandQueue,
    allocateur: ID3D12CommandAllocator,
    liste: ID3D12GraphicsCommandList,
    barriere: ID3D12Fence,
    evenement: HANDLE,
    valeur: u64,
}

impl Voie {
    pub(crate) fn nouvelle(materiel: &Materiel, genre: D3D12_COMMAND_LIST_TYPE) -> Resultat<Self> {
        let device = &materiel.device;
        let description = D3D12_COMMAND_QUEUE_DESC {
            Type: genre,
            ..Default::default()
        };
        // SAFETY : descriptions et types constants ; la liste est fermée aussitôt créée.
        unsafe {
            let file = device
                .CreateCommandQueue(&description)
                .pendant("la création de la file de calcul")?;
            let allocateur: ID3D12CommandAllocator = device
                .CreateCommandAllocator(genre)
                .pendant("la préparation du calcul")?;
            let liste: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, genre, &allocateur, None)
                .pendant("la préparation du calcul")?;
            liste.Close().pendant("la préparation du calcul")?;
            let barriere = device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .pendant("la synchronisation")?;
            let evenement = CreateEventW(None, false, false, None).pendant("la synchronisation")?;
            Ok(Self {
                file,
                allocateur,
                liste,
                barriere,
                evenement,
                valeur: 0,
            })
        }
    }

    /// Ouvre la liste, signature des shaders en place.
    pub(crate) fn commencer(&mut self, materiel: &Materiel) -> Resultat<ID3D12GraphicsCommandList> {
        // SAFETY : la carte a fini avec l'allocateur (chaque `executer` attend la fin).
        unsafe {
            self.allocateur.Reset().pendant("la préparation du calcul")?;
            self.liste
                .Reset(&self.allocateur, None)
                .pendant("la préparation du calcul")?;
            self.liste.SetComputeRootSignature(&materiel.racine);
        }
        Ok(self.liste.clone())
    }

    /// Envoie la liste et attend la fin. Un échec veut presque toujours dire que le pilote a lâché.
    pub(crate) fn executer(&mut self, materiel: &Materiel) -> Resultat<()> {
        // SAFETY : la liste est ouverte et complète ; l'évènement vit autant que la voie.
        unsafe {
            self.liste.Close().pendant("l'enregistrement du calcul")?;
            let commandes = [Some(
                self.liste
                    .cast::<ID3D12CommandList>()
                    .pendant("l'envoi du calcul")?,
            )];
            self.file.ExecuteCommandLists(&commandes);
            self.valeur += 1;
            self.file
                .Signal(&self.barriere, self.valeur)
                .pendant("la synchronisation avec la carte")
                .map_err(|e| materiel.avec_raison(e))?;
            if self.barriere.GetCompletedValue() >= self.valeur {
                return Ok(());
            }
            self.barriere
                .SetEventOnCompletion(self.valeur, self.evenement)
                .pendant("la synchronisation avec la carte")
                .map_err(|e| materiel.avec_raison(e))?;
            if WaitForSingleObject(self.evenement, ATTENTE_MAX_MS) == WAIT_OBJECT_0 {
                Ok(())
            } else {
                Err(materiel.avec_raison("La carte ne répond plus depuis 20 s.".to_owned()))
            }
        }
    }
}

impl Drop for Voie {
    fn drop(&mut self) {
        // SAFETY : évènement créé par nous, fermé une seule fois.
        let _ = unsafe { CloseHandle(self.evenement) };
    }
}

/// Fait attendre aux calculs suivants la fin des écritures du précédent.
pub(crate) fn apres_ecriture(liste: &ID3D12GraphicsCommandList, tampon: &ID3D12Resource) {
    let barriere = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                // SAFETY : la barrière emprunte le tampon sans prendre de référence ; elle ne lui survit pas.
                pResource: unsafe { std::mem::transmute_copy(tampon) },
            }),
        },
    };
    // SAFETY : une barrière complète.
    unsafe { liste.ResourceBarrier(&[barriere]) };
}

/// Les compteurs d'erreurs : tenus par la carte, rapatriés puis remis à zéro après chaque exécution.
pub(crate) struct Compteurs {
    rapport: ID3D12Resource,
    zero: ID3D12Resource,
    relecture: ID3D12Resource,
}

impl Compteurs {
    pub(crate) fn nouveaux(materiel: &Materiel) -> Resultat<Self> {
        let zero = reserver(
            &materiel.device,
            D3D12_HEAP_TYPE_UPLOAD,
            &description_tampon(OCTETS_COMPTEURS),
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
        )?;
        ecrire(&zero, &[0; 256])?;
        Ok(Self {
            rapport: materiel.tampon(OCTETS_COMPTEURS)?,
            zero,
            relecture: reserver(
                &materiel.device,
                D3D12_HEAP_TYPE_READBACK,
                &description_tampon(OCTETS_COMPTEURS),
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
            )?,
        })
    }

    /// Ouvre les compteurs aux shaders et les branche sur le second emplacement de la signature.
    pub(crate) fn brancher(&self, liste: &ID3D12GraphicsCommandList) {
        transition(
            liste,
            &self.rapport,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        // SAFETY : la signature a un tampon UAV à l'emplacement 1.
        unsafe { liste.SetComputeRootUnorderedAccessView(1, adresse(&self.rapport)) };
    }

    /// Termine la liste : copie des compteurs vers la mémoire lisible, puis remise à zéro.
    pub(crate) fn rapatrier(&self, liste: &ID3D12GraphicsCommandList) {
        transition(
            liste,
            &self.rapport,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        // SAFETY : les trois tampons ont la même taille.
        unsafe { liste.CopyBufferRegion(&self.relecture, 0, &self.rapport, 0, OCTETS_COMPTEURS) };
        transition(
            liste,
            &self.rapport,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        // SAFETY : idem.
        unsafe { liste.CopyBufferRegion(&self.rapport, 0, &self.zero, 0, OCTETS_COMPTEURS) };
    }

    /// Écrase le début d'un tampon par des zéros : la faute faite exprès par l'auto-contrôle.
    pub(crate) fn fausser(&self, liste: &ID3D12GraphicsCommandList, tampon: &ID3D12Resource) {
        transition(
            liste,
            tampon,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        // SAFETY : le tampon visé est plus grand que les compteurs.
        unsafe { liste.CopyBufferRegion(tampon, 0, &self.zero, 0, OCTETS_COMPTEURS) };
    }

    /// Les compteurs de la dernière exécution terminée.
    pub(crate) fn lire(&self) -> Resultat<[u32; MOTS_COMPTEURS]> {
        let mut mots = [0_u32; MOTS_COMPTEURS];
        let mut debut = std::ptr::null_mut();
        // SAFETY : tampon de relecture de 256 octets, soit exactement `mots` ; la carte a fini de l'écrire.
        unsafe {
            self.relecture
                .Map(0, None, Some(&mut debut))
                .pendant("la relecture des compteurs")?;
            std::ptr::copy_nonoverlapping(debut.cast::<u32>(), mots.as_mut_ptr(), MOTS_COMPTEURS);
            self.relecture.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        }
        Ok(mots)
    }
}

/// Les cases fautives rangées par la carte dans les compteurs : (numéro, attendu, relu), 8 au plus.
pub(crate) fn cases(mots: &[u32], nombre: u32) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
    let nombre = usize::try_from(nombre.min(8)).unwrap_or(0);
    mots.get(4..)
        .unwrap_or_default()
        .as_chunks::<3>()
        .0
        .iter()
        .take(nombre)
        .map(|[numero, attendu, relu]| (*numero, *attendu, *relu))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_cases_fautives_suivent_les_quatre_compteurs() {
        let mut mots = [0_u32; 64];
        mots[4..10].copy_from_slice(&[7, 1, 2, 9, 3, 4]);
        assert_eq!(cases(&mots, 2).collect::<Vec<_>>(), [(7, 1, 2), (9, 3, 4)]);
        assert_eq!(cases(&mots, 1000).count(), 8);
    }
}
