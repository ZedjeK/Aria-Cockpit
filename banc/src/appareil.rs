//! Le socle Direct3D 12 : choix de la carte (NVIDIA d'abord), file de commandes, chaîne d'affichage à trois tampons
//! sans V-Sync, ressources et synchronisation avec la carte.

// Tout ce module est un appel à Direct3D 12 et DXGI : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit
// ce qui le rend sûr.
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{BOOL, Interface};

/// Tampons d'affichage, et images en vol.
pub const TAMPONS: usize = 3;
const VENDEUR_NVIDIA: u32 = 0x10DE;
const ATTENTE_MAX_MS: u32 = 10_000;

/// Le message d'une erreur du banc : un texte français.
pub type Resultat<T> = Result<T, String>;

/// Explique un échec Direct3D : il veut presque toujours dire que le pilote a lâché.
pub(crate) fn expliquer(code: i32) -> String {
    // La représentation des HRESULT est la même en signé et non signé.
    match u32::from_ne_bytes(code.to_ne_bytes()) {
        0x887A_0005 => {
            "la carte a été retirée (DXGI_ERROR_DEVICE_REMOVED), généralement un plantage du pilote"
                .to_owned()
        }
        0x887A_0006 => {
            "la carte ne répond plus (DXGI_ERROR_DEVICE_HUNG), souvent un réglage instable".to_owned()
        }
        0x887A_0007 => "la carte a été réinitialisée (DXGI_ERROR_DEVICE_RESET)".to_owned(),
        0x887A_0020 => "erreur interne du pilote (DXGI_ERROR_DRIVER_INTERNAL_ERROR)".to_owned(),
        0x8007_000E => "mémoire insuffisante (E_OUTOFMEMORY)".to_owned(),
        autre => format!("code 0x{autre:08X}"),
    }
}

/// Ajoute à une erreur Windows ce qu'on était en train de faire.
pub(crate) trait Pendant<T> {
    fn pendant(self, quoi: &str) -> Resultat<T>;
}

impl<T> Pendant<T> for windows::core::Result<T> {
    fn pendant(self, quoi: &str) -> Resultat<T> {
        self.map_err(|e| format!("Échec pendant {quoi} : {}.", expliquer(e.code().0)))
    }
}

/// La version du pilote au format de Windows, et celle de NVIDIA quand la carte est la sienne.
fn versions_du_pilote(umd: i64, nvidia: bool) -> (String, Option<String>) {
    let [a, b, c, d, e, f, g, h] = umd.to_be_bytes();
    let parts = [[a, b], [c, d], [e, f], [g, h]].map(u16::from_be_bytes);
    let [p0, p1, p2, p3] = parts;
    let windows = format!("{p0}.{p1}.{p2}.{p3}");
    // NVIDIA range sa version dans les deux derniers nombres : 32.0.16.2140 est le pilote 621.40.
    let version = u32::from(p2 % 10) * 10_000 + u32::from(p3);
    let nvidia = nvidia.then(|| format!("{}.{:02}", version / 100, version % 100));
    (windows, nvidia)
}

/// Ce que le banc dit de la carte.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Carte {
    pub nom: String,
    pub vendor_id: String,
    pub device_id: String,
    pub memoire_mo: u64,
    pub pilote_windows: String,
    pub pilote_nvidia: Option<String>,
    pub cartes_detectees: Vec<String>,
}

fn nom_de(description: &[u16]) -> String {
    let fin = description
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(description.len());
    String::from_utf16_lossy(description.get(..fin).unwrap_or_default())
        .trim()
        .to_owned()
}

/// La carte retenue, avant qu'on s'en serve.
pub(crate) struct Choix {
    fabrique: IDXGIFactory6,
    pub(crate) adaptateur: IDXGIAdapter1,
    pub(crate) device: ID3D12Device,
    pub(crate) carte: Carte,
    /// Identifiant local de la carte : il permet de retrouver la même côté CUDA et dans les compteurs de Windows.
    pub(crate) luid: [u8; 8],
    /// Mémoire dédiée de la carte, en octets.
    pub(crate) memoire_dediee: u64,
}

/// Choisit la carte la plus performante (NVIDIA d'abord) qui sait Direct3D 12.
pub(crate) fn choisir() -> Resultat<Choix> {
    // SAFETY : création d'une fabrique DXGI, sans pointeur de notre part.
    let fabrique: IDXGIFactory6 =
        unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.pendant("l'accès à DXGI")?;

    let mut candidates: Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> = Vec::new();
    for rang in 0.. {
        // SAFETY : énumération ; l'erreur marque la fin de la liste.
        let Ok(adaptateur) = (unsafe {
            fabrique.EnumAdapterByGpuPreference::<IDXGIAdapter1>(rang, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
        }) else {
            break;
        };
        // SAFETY : l'adaptateur vient d'être rendu par DXGI.
        let description = unsafe { adaptateur.GetDesc1() }.pendant("la lecture de la carte")?;
        let logicielle =
            i32::try_from(description.Flags).is_ok_and(|f| f & DXGI_ADAPTER_FLAG_SOFTWARE.0 != 0);
        if !logicielle {
            candidates.push((adaptateur, description));
        }
    }
    let cartes_detectees = candidates
        .iter()
        .map(|(_, d)| {
            format!(
                "{} ({} Mo)",
                nom_de(&d.Description),
                d.DedicatedVideoMemory / (1024 * 1024)
            )
        })
        .collect();
    // NVIDIA d'abord, sinon l'ordre de Windows ; la première qui accepte le niveau 12_0.
    candidates.sort_by_key(|(_, d)| d.VendorId != VENDEUR_NVIDIA);
    let (adaptateur, description, device) = candidates
        .into_iter()
        .find_map(|(adaptateur, description)| {
            let mut device: Option<ID3D12Device> = None;
            // SAFETY : adaptateur valide, pointeur vers une option locale.
            unsafe { D3D12CreateDevice(&adaptateur, D3D_FEATURE_LEVEL_12_0, &mut device) }.ok()?;
            Some((adaptateur, description, device?))
        })
        .ok_or("Aucune carte graphique Direct3D 12 (niveau 12_0) n'a été trouvée.")?;

    // SAFETY : adaptateur valide, GUID constant.
    let umd = unsafe { adaptateur.CheckInterfaceSupport(&IDXGIDevice::IID) };
    let (pilote_windows, pilote_nvidia) = match umd {
        Ok(version) => versions_du_pilote(version, description.VendorId == VENDEUR_NVIDIA),
        Err(_) => ("inconnue".to_owned(), None),
    };
    let carte = Carte {
        nom: nom_de(&description.Description),
        vendor_id: format!("0x{:04X}", description.VendorId),
        device_id: format!("0x{:04X}", description.DeviceId),
        memoire_mo: u64::try_from(description.DedicatedVideoMemory / (1024 * 1024)).unwrap_or(0),
        pilote_windows,
        pilote_nvidia,
        cartes_detectees,
    };
    let mut luid = [0_u8; 8];
    let (bas, haut) = luid.split_at_mut(4);
    bas.copy_from_slice(&description.AdapterLuid.LowPart.to_le_bytes());
    haut.copy_from_slice(&description.AdapterLuid.HighPart.to_le_bytes());
    Ok(Choix {
        fabrique,
        memoire_dediee: u64::try_from(description.DedicatedVideoMemory).unwrap_or(0),
        adaptateur,
        device,
        carte,
        luid,
    })
}

/// La carte, sa file, sa chaîne d'affichage et la synchronisation.
pub struct Appareil {
    pub(crate) device: ID3D12Device,
    pub(crate) file: ID3D12CommandQueue,
    chaine: IDXGISwapChain3,
    allocateurs: Vec<ID3D12CommandAllocator>,
    tampons: Vec<ID3D12Resource>,
    fins: [u64; TAMPONS],
    vues: ID3D12DescriptorHeap,
    pas_vue: usize,
    barriere: ID3D12Fence,
    evenement: HANDLE,
    compteur: u64,
    dechirement: bool,
    liste: ID3D12GraphicsCommandList,
    pub largeur: u32,
    pub hauteur: u32,
    pub carte: Carte,
    /// Identifiant local de la carte : il permet de retrouver la même côté CUDA.
    pub luid: [u8; 8],
}

impl Appareil {
    /// Ouvre la carte la plus performante (NVIDIA d'abord) et la chaîne d'affichage de la fenêtre.
    ///
    /// # Errors
    /// Aucune carte Direct3D 12, ou refus de Windows.
    pub fn ouvrir(fenetre: HWND, largeur: u32, hauteur: u32, remarques: &mut Vec<String>) -> Resultat<Self> {
        let Choix {
            fabrique,
            device,
            carte,
            luid,
            ..
        } = choisir()?;

        let descripteur_file = D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        };
        // SAFETY : description complète sur la pile.
        let file: ID3D12CommandQueue =
            unsafe { device.CreateCommandQueue(&descripteur_file) }.pendant("la création de la file")?;

        // Sans V-Sync il faut l'autorisation de « tearing ».
        let mut autorise = BOOL(0);
        // SAFETY : le pointeur et la taille désignent le même BOOL local.
        let lu = unsafe {
            fabrique.CheckFeatureSupport(
                DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                (&raw mut autorise).cast(),
                u32::try_from(size_of::<BOOL>()).unwrap_or(4),
            )
        };
        let dechirement = lu.is_ok() && autorise.as_bool();
        if !dechirement {
            remarques.push("Affichage sans V-Sync non pris en charge : les FPS sont plafonnés à la fréquence de l'écran.".to_owned());
        }

        let chaine_voulue = DXGI_SWAP_CHAIN_DESC1 {
            Width: largeur,
            Height: hauteur,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            BufferCount: u32::try_from(TAMPONS).unwrap_or(3),
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: if dechirement {
                u32::try_from(DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0).unwrap_or(0)
            } else {
                0
            },
            ..Default::default()
        };
        // SAFETY : file et fenêtre valides, description complète sur la pile.
        let chaine: IDXGISwapChain3 =
            unsafe { fabrique.CreateSwapChainForHwnd(&file, fenetre, &chaine_voulue, None, None) }
                .and_then(|c| c.cast())
                .pendant("la création de l'affichage")?;
        // SAFETY : fenêtre valide.
        unsafe { fabrique.MakeWindowAssociation(fenetre, DXGI_MWA_NO_ALT_ENTER) }
            .pendant("le réglage de la fenêtre")?;

        let vues = tas(&device, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, TAMPONS, false)?;
        // SAFETY : type de tas constant.
        let pas_vue =
            unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) } as usize;
        // Les shaders calculent en linéaire : la vue sRGB convertit à l'écriture.
        let vue_srgb = D3D12_RENDER_TARGET_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut tampons = Vec::with_capacity(TAMPONS);
        let mut allocateurs = Vec::with_capacity(TAMPONS);
        // SAFETY : le tas a TAMPONS places.
        let premiere = unsafe { vues.GetCPUDescriptorHandleForHeapStart() };
        for rang in 0..TAMPONS {
            // SAFETY : rang plus petit que le nombre de tampons de la chaîne.
            let tampon: ID3D12Resource = unsafe { chaine.GetBuffer(u32::try_from(rang).unwrap_or(0)) }
                .pendant("l'accès à l'affichage")?;
            let place = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: premiere.ptr + rang * pas_vue,
            };
            // SAFETY : ressource et place valides.
            unsafe { device.CreateRenderTargetView(&tampon, Some(&vue_srgb), place) };
            tampons.push(tampon);
            // SAFETY : type constant.
            allocateurs.push(
                unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                    .pendant("la préparation des commandes")?,
            );
        }
        let allocateur = allocateurs.first().ok_or("Aucun tampon d'affichage.")?;
        let liste = nouvelle_liste(&device, allocateur)?;
        // SAFETY : valeurs constantes.
        let barriere: ID3D12Fence =
            unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.pendant("la synchronisation")?;
        // SAFETY : évènement anonyme à remise automatique.
        let evenement = unsafe { CreateEventW(None, false, false, None) }.pendant("la synchronisation")?;

        Ok(Self {
            device,
            file,
            chaine,
            allocateurs,
            tampons,
            fins: [0; TAMPONS],
            vues,
            pas_vue,
            barriere,
            evenement,
            compteur: 0,
            dechirement,
            liste,
            largeur,
            hauteur,
            carte,
            luid,
        })
    }

    /// Le rang du tampon d'affichage courant.
    #[must_use]
    pub fn rang(&self) -> usize {
        // SAFETY : lecture sans argument.
        let rang = unsafe { self.chaine.GetCurrentBackBufferIndex() };
        rang as usize % TAMPONS
    }

    /// Attend que le tampon courant soit libre et ouvre la liste de l'image. Rend la liste, le tampon et sa vue.
    ///
    /// # Errors
    /// La carte ne répond plus.
    pub(crate) fn commencer_image(
        &mut self,
    ) -> Resultat<(
        ID3D12GraphicsCommandList,
        ID3D12Resource,
        D3D12_CPU_DESCRIPTOR_HANDLE,
    )> {
        let rang = self.rang();
        let fin = self.fins.get(rang).copied().unwrap_or(0);
        self.attendre(fin, "l'image précédente")?;
        let (allocateur, tampon) = self
            .allocateurs
            .get(rang)
            .zip(self.tampons.get(rang))
            .ok_or("Tampon d'affichage introuvable.")?;
        // SAFETY : la carte a fini avec cet allocateur (barrière attendue ci-dessus).
        unsafe {
            allocateur.Reset().pendant("la préparation de l'image")?;
            self.liste
                .Reset(allocateur, None)
                .pendant("la préparation de l'image")?;
        }
        // SAFETY : le tas a TAMPONS places.
        let premiere = unsafe { self.vues.GetCPUDescriptorHandleForHeapStart() };
        let vue = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: premiere.ptr + rang * self.pas_vue,
        };
        Ok((self.liste.clone(), tampon.clone(), vue))
    }

    /// Envoie la liste à la carte et affiche l'image sans attendre la synchronisation verticale.
    ///
    /// # Errors
    /// Le pilote a lâché.
    pub(crate) fn finir_image(&mut self) -> Resultat<()> {
        let rang = self.rang();
        let liste = self.liste.clone();
        self.soumettre(&liste)?;
        let drapeaux = if self.dechirement {
            DXGI_PRESENT_ALLOW_TEARING
        } else {
            DXGI_PRESENT(0)
        };
        // SAFETY : chaîne valide, drapeaux cohérents avec sa création.
        unsafe { self.chaine.Present(0, drapeaux) }
            .ok()
            .pendant("l'affichage de l'image")
            .map_err(|e| self.avec_raison(e))?;
        let fin = self.signaler()?;
        if let Some(place) = self.fins.get_mut(rang) {
            *place = fin;
        }
        Ok(())
    }

    /// Affiche une image sombre : ce que la fenêtre montre quand rien n'y est dessiné.
    ///
    /// # Errors
    /// Le pilote a lâché.
    pub(crate) fn ecran_sombre(&mut self) -> Resultat<()> {
        let (liste, tampon, vue) = self.commencer_image()?;
        transition(
            &liste,
            &tampon,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        // Valeurs linéaires : à l'écran, le fond du thème (#06101c).
        // SAFETY : la vue est celle du tampon, en état de cible de rendu.
        unsafe { liste.ClearRenderTargetView(vue, &[0.002, 0.005, 0.012, 1.0], None) };
        transition(
            &liste,
            &tampon,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PRESENT,
        );
        self.finir_image()
    }

    /// Ferme la liste et l'envoie à la file.
    fn soumettre(&self, liste: &ID3D12GraphicsCommandList) -> Resultat<()> {
        // SAFETY : la liste est ouverte et complète.
        unsafe { liste.Close() }.pendant("l'enregistrement des commandes")?;
        let commandes = [Some(
            liste
                .cast::<ID3D12CommandList>()
                .pendant("l'envoi des commandes")?,
        )];
        // SAFETY : la liste est fermée.
        unsafe { self.file.ExecuteCommandLists(&commandes) };
        Ok(())
    }

    /// Exécute une liste ponctuelle, hors affichage, et attend qu'elle soit finie.
    ///
    /// # Errors
    /// La carte ne répond plus.
    pub(crate) fn executer(&mut self, liste: &ID3D12GraphicsCommandList) -> Resultat<()> {
        self.soumettre(liste)?;
        self.attendre_la_carte()
    }

    /// Attend que la carte ait fini tout ce qui a été envoyé.
    ///
    /// # Errors
    /// La carte ne répond plus.
    pub fn attendre_la_carte(&mut self) -> Resultat<()> {
        let fin = self.signaler()?;
        self.attendre(fin, "la fin du travail en cours")
    }

    fn signaler(&mut self) -> Resultat<u64> {
        self.compteur += 1;
        // SAFETY : file et barrière valides.
        unsafe { self.file.Signal(&self.barriere, self.compteur) }
            .pendant("la synchronisation avec la carte")
            .map_err(|e| self.avec_raison(e))?;
        Ok(self.compteur)
    }

    fn attendre(&self, fin: u64, quoi: &str) -> Resultat<()> {
        // SAFETY : lecture de la barrière, puis évènement qui vit aussi longtemps que l'appareil.
        unsafe {
            if self.barriere.GetCompletedValue() >= fin {
                return Ok(());
            }
            self.barriere
                .SetEventOnCompletion(fin, self.evenement)
                .pendant("la synchronisation avec la carte")?;
            if WaitForSingleObject(self.evenement, ATTENTE_MAX_MS) == WAIT_OBJECT_0 {
                Ok(())
            } else {
                Err(self.avec_raison(format!(
                    "La carte ne répond plus : plus de 10 s d'attente pour {quoi}."
                )))
            }
        }
    }

    /// Ajoute la raison que Windows donne quand la carte a été retirée.
    fn avec_raison(&self, message: String) -> String {
        // SAFETY : lecture de l'état du périphérique.
        match unsafe { self.device.GetDeviceRemovedReason() } {
            Ok(()) => message,
            Err(e) => format!("{message} Raison donnée par Windows : {}.", expliquer(e.code().0)),
        }
    }

    /// Un tampon en mémoire vidéo rempli de `donnees`, passé à l'état `etat`.
    ///
    /// # Errors
    /// Mémoire insuffisante, ou la carte ne répond plus.
    pub(crate) fn tampon(&mut self, donnees: &[u8], etat: D3D12_RESOURCE_STATES) -> Resultat<ID3D12Resource> {
        let taille = u64::try_from(donnees.len()).map_err(|e| e.to_string())?;
        let destination = reserver(
            &self.device,
            D3D12_HEAP_TYPE_DEFAULT,
            &description_tampon(taille),
            D3D12_RESOURCE_STATE_COMMON,
            None,
        )?;
        let relais = reserver(
            &self.device,
            D3D12_HEAP_TYPE_UPLOAD,
            &description_tampon(taille),
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
        )?;
        ecrire(&relais, donnees)?;
        // SAFETY : type constant.
        let allocateur: ID3D12CommandAllocator =
            unsafe { self.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .pendant("la copie vers la carte")?;
        let liste = nouvelle_liste(&self.device, &allocateur)?;
        // SAFETY : les deux tampons ont `taille` octets et vivent jusqu'à la fin de l'exécution, attendue ci-dessous.
        unsafe {
            liste.Reset(&allocateur, None).pendant("la copie vers la carte")?;
            // Un tampon passe seul de COMMON à COPY_DEST à la copie.
            liste.CopyBufferRegion(&destination, 0, &relais, 0, taille);
        }
        transition(&liste, &destination, D3D12_RESOURCE_STATE_COPY_DEST, etat);
        self.executer(&liste)?;
        Ok(destination)
    }
}

impl Drop for Appareil {
    fn drop(&mut self) {
        // Les images en vol utilisent les ressources ; une carte déjà perdue n'empêche pas la fermeture.
        let _ = self.attendre_la_carte();
        // SAFETY : évènement créé par nous, fermé une seule fois.
        let _ = unsafe { CloseHandle(self.evenement) };
    }
}

/// Une liste de commandes, fermée, prête à être rouverte.
pub(crate) fn nouvelle_liste(
    device: &ID3D12Device,
    allocateur: &ID3D12CommandAllocator,
) -> Resultat<ID3D12GraphicsCommandList> {
    // SAFETY : allocateur valide ; la liste est fermée aussitôt.
    unsafe {
        let liste: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocateur, None)
            .pendant("la préparation des commandes")?;
        liste.Close().pendant("la préparation des commandes")?;
        Ok(liste)
    }
}

/// Un tas de `places` descripteurs.
pub(crate) fn tas(
    device: &ID3D12Device,
    genre: D3D12_DESCRIPTOR_HEAP_TYPE,
    places: usize,
    visible: bool,
) -> Resultat<ID3D12DescriptorHeap> {
    let description = D3D12_DESCRIPTOR_HEAP_DESC {
        Type: genre,
        NumDescriptors: u32::try_from(places).map_err(|e| e.to_string())?,
        Flags: if visible {
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE
        } else {
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE
        },
        NodeMask: 0,
    };
    // SAFETY : description complète sur la pile.
    unsafe { device.CreateDescriptorHeap(&description) }.pendant("la préparation des vues")
}

pub(crate) fn description_tampon(taille: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: taille,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

/// Réserve une ressource dans le tas voulu.
pub(crate) fn reserver(
    device: &ID3D12Device,
    tas: D3D12_HEAP_TYPE,
    description: &D3D12_RESOURCE_DESC,
    etat: D3D12_RESOURCE_STATES,
    effacement: Option<&D3D12_CLEAR_VALUE>,
) -> Resultat<ID3D12Resource> {
    let proprietes = D3D12_HEAP_PROPERTIES {
        Type: tas,
        ..Default::default()
    };
    let mut ressource: Option<ID3D12Resource> = None;
    // SAFETY : descriptions complètes, pointeur vers une option locale.
    unsafe {
        device.CreateCommittedResource(
            &proprietes,
            D3D12_HEAP_FLAG_NONE,
            description,
            etat,
            effacement.map(std::ptr::from_ref),
            &mut ressource,
        )
    }
    .pendant("la réservation de mémoire sur la carte")?;
    ressource.ok_or_else(|| "La carte n'a pas rendu la mémoire demandée.".to_owned())
}

/// Copie `donnees` au début d'une ressource visible du processeur.
pub(crate) fn ecrire(ressource: &ID3D12Resource, donnees: &[u8]) -> Resultat<()> {
    // SAFETY : lecture de la description d'une ressource valide.
    let taille = unsafe { ressource.GetDesc() }.Width;
    if u64::try_from(donnees.len()).map_err(|e| e.to_string())? > taille {
        return Err("Données plus grandes que le tampon de la carte.".to_owned());
    }
    let mut adresse = std::ptr::null_mut();
    // SAFETY : la ressource est dans un tas d'envoi ; la longueur copiée tient dans sa taille (contrôlée ci-dessus).
    unsafe {
        ressource
            .Map(0, None, Some(&mut adresse))
            .pendant("l'écriture vers la carte")?;
        std::ptr::copy_nonoverlapping(donnees.as_ptr(), adresse.cast::<u8>(), donnees.len());
        ressource.Unmap(0, None);
    }
    Ok(())
}

/// Fait passer une ressource d'un état à un autre.
pub(crate) fn transition(
    liste: &ID3D12GraphicsCommandList,
    ressource: &ID3D12Resource,
    de: D3D12_RESOURCE_STATES,
    vers: D3D12_RESOURCE_STATES,
) {
    let barriere = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY : la barrière emprunte la ressource sans prendre de référence ; elle ne lui survit pas.
                pResource: unsafe { std::mem::transmute_copy(ressource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: de,
                StateAfter: vers,
            }),
        },
    };
    // SAFETY : une barrière complète.
    unsafe { liste.ResourceBarrier(&[barriere]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_version_nvidia_se_lit_dans_celle_de_windows() {
        let umd = (32_i64 << 48) | (16_i64 << 16) | 2140;
        assert_eq!(
            versions_du_pilote(umd, true),
            ("32.0.16.2140".to_owned(), Some("621.40".to_owned()))
        );
        assert_eq!(versions_du_pilote(umd, false).1, None);
    }

    #[test]
    fn un_echec_du_pilote_est_dit_en_clair() {
        assert!(expliquer(i32::from_ne_bytes(0x887A_0006_u32.to_ne_bytes())).contains("HUNG"));
        assert_eq!(expliquer(5), "code 0x00000005");
    }
}
