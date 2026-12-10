//! Le rendu d'une image, dans l'ordre d'un jeu :
//! ombres du soleil, puis scène à la définition interne (ciel, terrain, tours et rochers), occlusion ambiante et
//! halo, enfin image finale à la taille de l'écran. L'image de contrôle refait le même chemin à un instant fixe.

// Tout ce module enregistre des commandes Direct3D 12 : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit
// ce qui le rend sûr.
#![allow(unsafe_code)]

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::appareil::{
    Appareil, Pendant, Resultat, TAMPONS, description_tampon, ecrire, nouvelle_liste, reserver, tas,
    transition,
};
use crate::prereglage::Prereglage;
use crate::scene;

/// L'instant de la scène de l'image de contrôle : le même à chaque vérification.
const INSTANT_DE_CONTROLE: f32 = 7.5;

const FORMAT_HDR: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const FORMAT_NORMALES: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const FORMAT_OCCLUSION: DXGI_FORMAT = DXGI_FORMAT_R16_FLOAT;
const FORMAT_HALO: DXGI_FORMAT = DXGI_FORMAT_R11G11B10_FLOAT;
const FORMAT_PROFONDEUR: DXGI_FORMAT = DXGI_FORMAT_D32_FLOAT;
const FORMAT_FINAL: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;
const FORMAT_CONTROLE: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
/// Correspondance par défaut des composantes d'une vue de texture.
const COMPOSANTES: u32 = 0x1688;

const PLACES_RTV: usize = 32;
const PLACES_DSV: usize = 4;
const PLACES_SRV: usize = 64;

macro_rules! shader {
    ($nom:literal) => {
        include_bytes!(concat!("../shaders/", $nom, ".cso")).as_slice()
    };
}

/// Une texture de rendu et son état courant.
struct Texture {
    ressource: ID3D12Resource,
    etat: D3D12_RESOURCE_STATES,
    largeur: u32,
    hauteur: u32,
    vue: D3D12_CPU_DESCRIPTOR_HANDLE,
}

impl Texture {
    fn passer(&mut self, liste: &ID3D12GraphicsCommandList, vers: D3D12_RESOURCE_STATES) {
        if self.etat != vers {
            transition(liste, &self.ressource, self.etat, vers);
            self.etat = vers;
        }
    }

    fn cadre(&self) -> (D3D12_VIEWPORT, RECT) {
        plein_cadre(self.largeur, self.hauteur)
    }
}

fn plein_cadre(largeur: u32, hauteur: u32) -> (D3D12_VIEWPORT, RECT) {
    (
        D3D12_VIEWPORT {
            Width: largeur as f32,
            Height: hauteur as f32,
            MaxDepth: 1.0,
            ..Default::default()
        },
        rectangle(largeur, hauteur),
    )
}

fn rectangle(largeur: u32, hauteur: u32) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: i32::try_from(largeur).unwrap_or(i32::MAX),
        bottom: i32::try_from(hauteur).unwrap_or(i32::MAX),
    }
}

/// Un tas de descripteurs à attribution séquentielle, remis à zéro quand les cibles se reconstruisent.
struct Tas {
    tas: ID3D12DescriptorHeap,
    pas: usize,
    places: usize,
    pris: usize,
}

impl Tas {
    fn nouveau(
        device: &ID3D12Device,
        genre: D3D12_DESCRIPTOR_HEAP_TYPE,
        places: usize,
        visible: bool,
    ) -> Resultat<Self> {
        // SAFETY : type de tas constant.
        let pas = unsafe { device.GetDescriptorHandleIncrementSize(genre) } as usize;
        Ok(Self {
            tas: tas(device, genre, places, visible)?,
            pas,
            places,
            pris: 0,
        })
    }

    fn prendre(&mut self, nombre: usize) -> Resultat<usize> {
        if self.pris + nombre > self.places {
            return Err("Tas de descripteurs plein.".to_owned());
        }
        let rang = self.pris;
        self.pris += nombre;
        Ok(rang)
    }

    fn cpu(&self, rang: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY : lecture du début d'un tas valide.
        let debut = unsafe { self.tas.GetCPUDescriptorHandleForHeapStart() };
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: debut.ptr + rang * self.pas,
        }
    }

    fn gpu(&self, rang: usize) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        // SAFETY : lecture du début d'un tas visible de la carte.
        let debut = unsafe { self.tas.GetGPUDescriptorHandleForHeapStart() };
        D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: debut.ptr + (rang * self.pas) as u64,
        }
    }
}

/// Les constantes d'une passe d'effets (`cbuffer Post`), huit mots de 32 bits.
#[derive(Clone, Copy, Default)]
struct Effet {
    texel: [f32; 2],
    avancement: f32,
    echantillons: u32,
    force_halo: f32,
    force_occlusion: f32,
    exposition: f32,
    mode: u32,
}

impl Effet {
    fn mots(self) -> [u32; 8] {
        [
            self.texel[0].to_bits(),
            self.texel[1].to_bits(),
            self.avancement.to_bits(),
            self.echantillons,
            self.force_halo.to_bits(),
            self.force_occlusion.to_bits(),
            self.exposition.to_bits(),
            self.mode,
        ]
    }
}

struct Cibles {
    hdr: Texture,
    normales: Texture,
    profondeur: Texture,
    ombre: Texture,
    occlusion: Option<Texture>,
    halo: Vec<Texture>,
    controle: Texture,
    relecture: ID3D12Resource,
    empreinte: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    taille_relecture: u64,
    table_ombre: usize,
    table_occlusion: usize,
    table_finale: usize,
    tables_reduction: Vec<usize>,
    tables_agrandissement: Vec<usize>,
}

struct Terrain {
    indices: ID3D12Resource,
    nombre: u32,
    resolution: u32,
}

struct Passes {
    ciel: ID3D12PipelineState,
    terrain: ID3D12PipelineState,
    objets: ID3D12PipelineState,
    ombre_terrain: ID3D12PipelineState,
    ombre_objets: ID3D12PipelineState,
    occlusion: ID3D12PipelineState,
    reduction: ID3D12PipelineState,
    agrandissement: ID3D12PipelineState,
    finale: ID3D12PipelineState,
    controle: ID3D12PipelineState,
}

/// Tout ce qu'il faut pour dessiner la scène à une définition et un préréglage.
pub struct Rendu {
    racine_scene: ID3D12RootSignature,
    racine_effets: ID3D12RootSignature,
    passes: Passes,
    allocateur_controle: ID3D12CommandAllocator,
    liste_controle: ID3D12GraphicsCommandList,
    sommets: ID3D12Resource,
    indices: ID3D12Resource,
    constantes: Vec<ID3D12Resource>,
    rtv: Tas,
    dsv: Tas,
    srv: Tas,
    terrain: Option<Terrain>,
    cibles: Option<Cibles>,
    prereglage: Prereglage,
    largeur: u32,
    hauteur: u32,
}

/// Ce qu'une chaîne de rendu fait de la profondeur et du mélange.
#[derive(Clone, Copy, PartialEq)]
enum Genre {
    /// Le ciel : au format de la profondeur, sans la tester.
    Ciel,
    Scene,
    Ombre,
    /// Une passe d'effet, sans profondeur.
    Effet,
    /// Une passe d'effet ajoutée à ce que la cible contient.
    Addition,
}

fn code(octets: &[u8]) -> D3D12_SHADER_BYTECODE {
    D3D12_SHADER_BYTECODE {
        pShaderBytecode: octets.as_ptr().cast(),
        BytecodeLength: octets.len(),
    }
}

fn melange(additif: bool) -> D3D12_BLEND_DESC {
    let mut description = D3D12_BLEND_DESC::default();
    let cible = D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: additif.into(),
        SrcBlend: if additif {
            D3D12_BLEND_SRC_ALPHA
        } else {
            D3D12_BLEND_ONE
        },
        DestBlend: if additif {
            D3D12_BLEND_ONE
        } else {
            D3D12_BLEND_ZERO
        },
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: if additif {
            D3D12_BLEND_SRC_ALPHA
        } else {
            D3D12_BLEND_ONE
        },
        DestBlendAlpha: if additif {
            D3D12_BLEND_ONE
        } else {
            D3D12_BLEND_ZERO
        },
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: 0x0F,
        ..Default::default()
    };
    description.RenderTarget = [cible; 8];
    description
}

/// Une chaîne de rendu. La disposition des sommets n'est donnée qu'aux objets.
fn chaine(
    device: &ID3D12Device,
    racine: &ID3D12RootSignature,
    vs: &[u8],
    ps: Option<&[u8]>,
    disposition: &[D3D12_INPUT_ELEMENT_DESC],
    genre: Genre,
    cibles: &[DXGI_FORMAT],
) -> Resultat<ID3D12PipelineState> {
    let ombre = genre == Genre::Ombre;
    let profondeur = matches!(genre, Genre::Scene | Genre::Ombre);
    let mut description = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        // SAFETY : la description emprunte la signature sans prendre de référence ; elle ne lui survit pas.
        pRootSignature: unsafe { std::mem::transmute_copy(racine) },
        VS: code(vs),
        PS: ps.map(code).unwrap_or_default(),
        BlendState: melange(genre == Genre::Addition),
        SampleMask: u32::MAX,
        RasterizerState: D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            SlopeScaledDepthBias: if ombre { 2.0 } else { 0.0 },
            DepthClipEnable: true.into(),
            ..Default::default()
        },
        DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
            DepthEnable: profondeur.into(),
            DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
            DepthFunc: D3D12_COMPARISON_FUNC_LESS,
            ..Default::default()
        },
        InputLayout: D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: if disposition.is_empty() {
                std::ptr::null()
            } else {
                disposition.as_ptr()
            },
            NumElements: u32::try_from(disposition.len()).unwrap_or(0),
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: u32::try_from(cibles.len()).unwrap_or(0),
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        DSVFormat: if matches!(genre, Genre::Effet | Genre::Addition) {
            DXGI_FORMAT_UNKNOWN
        } else {
            FORMAT_PROFONDEUR
        },
        ..Default::default()
    };
    for (place, format) in description.RTVFormats.iter_mut().zip(cibles) {
        *place = *format;
    }
    // SAFETY : tous les pointeurs de la description vivent pendant l'appel.
    unsafe { device.CreateGraphicsPipelineState(&description) }.pendant("la préparation des shaders")
}

impl Rendu {
    /// Prépare les shaders, le cube et les tampons de constantes.
    ///
    /// # Errors
    /// Shader refusé par le pilote, ou mémoire insuffisante.
    pub fn nouveau(appareil: &mut Appareil) -> Resultat<Self> {
        let device = appareil.device.clone();
        // Les signatures racines sont écrites dans les shaders et lues dans le code compilé.
        // SAFETY : octets d'un shader compilé, intégré à l'exe.
        let racine_scene: ID3D12RootSignature =
            unsafe { device.CreateRootSignature(0, shader!("VSTerrain")) }
                .pendant("la préparation des shaders")?;
        // SAFETY : idem.
        let racine_effets: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, shader!("VSFull")) }
            .pendant("la préparation des shaders")?;

        let element = |nom: PCSTR, decalage: u32| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: nom,
            Format: DXGI_FORMAT_R32G32B32_FLOAT,
            AlignedByteOffset: decalage,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            ..Default::default()
        };
        let sommets_objets = [element(s!("POSITION"), 0), element(s!("NORMAL"), 12)];
        let scene = [FORMAT_HDR, FORMAT_NORMALES];
        let passe_scene = |vs, ps: Option<&[u8]>, disposition: &[D3D12_INPUT_ELEMENT_DESC], genre| {
            let cibles: &[DXGI_FORMAT] = if genre == Genre::Ombre { &[] } else { &scene };
            chaine(&device, &racine_scene, vs, ps, disposition, genre, cibles)
        };
        let effet = |ps, format: DXGI_FORMAT, genre| {
            chaine(
                &device,
                &racine_effets,
                shader!("VSFull"),
                Some(ps),
                &[],
                genre,
                &[format],
            )
        };
        let passes = Passes {
            ciel: passe_scene(shader!("VSSky"), Some(shader!("PSSky")), &[], Genre::Ciel)?,
            terrain: passe_scene(
                shader!("VSTerrain"),
                Some(shader!("PSTerrain")),
                &[],
                Genre::Scene,
            )?,
            objets: passe_scene(
                shader!("VSObjects"),
                Some(shader!("PSObjects")),
                &sommets_objets,
                Genre::Scene,
            )?,
            ombre_terrain: passe_scene(shader!("VSTerrain"), None, &[], Genre::Ombre)?,
            ombre_objets: passe_scene(shader!("VSObjects"), None, &sommets_objets, Genre::Ombre)?,
            occlusion: effet(shader!("PSSsao"), FORMAT_OCCLUSION, Genre::Effet)?,
            reduction: effet(shader!("PSBloomDown"), FORMAT_HALO, Genre::Effet)?,
            agrandissement: effet(shader!("PSBloomUp"), FORMAT_HALO, Genre::Addition)?,
            finale: effet(shader!("PSComposite"), FORMAT_FINAL, Genre::Effet)?,
            controle: effet(shader!("PSComposite"), FORMAT_CONTROLE, Genre::Effet)?,
        };
        // SAFETY : type constant.
        let allocateur_controle: ID3D12CommandAllocator =
            unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .pendant("la préparation des commandes")?;
        let liste_controle = nouvelle_liste(&device, &allocateur_controle)?;

        let (sommets, indices) = scene::cube();
        let octets_sommets: Vec<u8> = sommets.iter().flat_map(|v| v.to_le_bytes()).collect();
        let octets_indices: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let sommets = appareil.tampon(&octets_sommets, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER)?;
        let indices = appareil.tampon(&octets_indices, D3D12_RESOURCE_STATE_INDEX_BUFFER)?;

        // Un tampon de constantes par image en vol.
        let constantes = (0..TAMPONS)
            .map(|_| {
                reserver(
                    &device,
                    D3D12_HEAP_TYPE_UPLOAD,
                    &description_tampon(scene::OCTETS_CONSTANTES as u64),
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                    None,
                )
            })
            .collect::<Resultat<Vec<_>>>()?;

        Ok(Self {
            rtv: Tas::nouveau(&device, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, PLACES_RTV, false)?,
            dsv: Tas::nouveau(&device, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, PLACES_DSV, false)?,
            srv: Tas::nouveau(&device, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, PLACES_SRV, true)?,
            racine_scene,
            racine_effets,
            passes,
            allocateur_controle,
            liste_controle,
            sommets,
            indices,
            constantes,
            terrain: None,
            cibles: None,
            prereglage: Prereglage::ELEVE,
            largeur: 0,
            hauteur: 0,
        })
    }

    /// Une cible de couleur, à l'état de lecture.
    fn couleur(
        &mut self,
        device: &ID3D12Device,
        format: DXGI_FORMAT,
        largeur: u32,
        hauteur: u32,
        fond: [f32; 4],
    ) -> Resultat<Texture> {
        let place = self.rtv.prendre(1)?;
        let vue = self.rtv.cpu(place);
        let effacement = D3D12_CLEAR_VALUE {
            Format: format,
            Anonymous: D3D12_CLEAR_VALUE_0 { Color: fond },
        };
        let etat = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let ressource = reserver(
            device,
            D3D12_HEAP_TYPE_DEFAULT,
            &description_texture(format, largeur, hauteur, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET),
            etat,
            Some(&effacement),
        )?;
        // SAFETY : ressource et place valides.
        unsafe { device.CreateRenderTargetView(&ressource, None, vue) };
        Ok(Texture {
            ressource,
            etat,
            largeur,
            hauteur,
            vue,
        })
    }

    /// Une cible de profondeur ; `format` sans type quand on la relit aussi.
    fn cible_profondeur(
        &mut self,
        device: &ID3D12Device,
        format: DXGI_FORMAT,
        largeur: u32,
        hauteur: u32,
        etat: D3D12_RESOURCE_STATES,
    ) -> Resultat<Texture> {
        let place = self.dsv.prendre(1)?;
        let vue = self.dsv.cpu(place);
        let effacement = D3D12_CLEAR_VALUE {
            Format: FORMAT_PROFONDEUR,
            Anonymous: D3D12_CLEAR_VALUE_0 {
                DepthStencil: D3D12_DEPTH_STENCIL_VALUE {
                    Depth: 1.0,
                    Stencil: 0,
                },
            },
        };
        let ressource = reserver(
            device,
            D3D12_HEAP_TYPE_DEFAULT,
            &description_texture(format, largeur, hauteur, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL),
            etat,
            Some(&effacement),
        )?;
        let description = D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: FORMAT_PROFONDEUR,
            ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        // SAFETY : ressource et place valides.
        unsafe { device.CreateDepthStencilView(&ressource, Some(&description), vue) };
        Ok(Texture {
            ressource,
            etat,
            largeur,
            hauteur,
            vue,
        })
    }

    /// Quatre vues de texture consécutives (t0 à t3) ; les places vides reçoivent une vue nulle.
    fn table(
        &mut self,
        device: &ID3D12Device,
        textures: &[(Option<&ID3D12Resource>, DXGI_FORMAT)],
    ) -> Resultat<usize> {
        let debut = self.srv.prendre(4)?;
        for rang in 0..4 {
            let (ressource, format) = textures
                .get(rang)
                .copied()
                .unwrap_or((None, DXGI_FORMAT_R8G8B8A8_UNORM));
            let description = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if ressource.is_some() {
                    format
                } else {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                },
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: COMPOSANTES,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            // SAFETY : description complète, place réservée ci-dessus.
            unsafe {
                device.CreateShaderResourceView(ressource, Some(&description), self.srv.cpu(debut + rang))
            };
        }
        Ok(debut)
    }

    /// Prépare un préréglage à une définition : cibles de rendu, carte d'ombre, maillage du terrain.
    ///
    /// # Errors
    /// Mémoire vidéo insuffisante, ou la carte ne répond plus.
    pub fn configurer(
        &mut self,
        appareil: &mut Appareil,
        p: Prereglage,
        largeur: u32,
        hauteur: u32,
    ) -> Resultat<()> {
        appareil.attendre_la_carte()?;
        self.cibles = None;
        self.prereglage = p;
        self.largeur = largeur;
        self.hauteur = hauteur;
        let device = appareil.device.clone();

        if self.terrain.as_ref().is_none_or(|t| t.resolution != p.terrain) {
            self.terrain = None;
            let indices = scene::indices_du_terrain(p.terrain);
            let octets: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.terrain = Some(Terrain {
                indices: appareil.tampon(&octets, D3D12_RESOURCE_STATE_INDEX_BUFFER)?,
                nombre: u32::try_from(indices.len()).map_err(|e| e.to_string())?,
                resolution: p.terrain,
            });
        }

        self.rtv.pris = 0;
        self.dsv.pris = 0;
        self.srv.pris = 0;
        let noir = [0.0; 4];
        let hdr = self.couleur(&device, FORMAT_HDR, largeur, hauteur, noir)?;
        let normales = self.couleur(&device, FORMAT_NORMALES, largeur, hauteur, noir)?;
        let profondeur = self.cible_profondeur(
            &device,
            FORMAT_PROFONDEUR,
            largeur,
            hauteur,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        )?;
        let ombre = self.cible_profondeur(
            &device,
            DXGI_FORMAT_R32_TYPELESS,
            p.ombre,
            p.ombre,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )?;
        let occlusion = if p.ssao > 0 {
            Some(self.couleur(&device, FORMAT_OCCLUSION, largeur, hauteur, [1.0; 4])?)
        } else {
            None
        };
        let halo = (0..p.halo)
            .map(|i| {
                self.couleur(
                    &device,
                    FORMAT_HALO,
                    (largeur >> (i + 1)).max(1),
                    (hauteur >> (i + 1)).max(1),
                    noir,
                )
            })
            .collect::<Resultat<Vec<_>>>()?;
        let controle = self.couleur(&device, FORMAT_CONTROLE, largeur, hauteur, [0.0, 0.0, 0.0, 1.0])?;

        let mut empreinte = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut taille_relecture = 0_u64;
        // SAFETY : une sous-ressource, un emplacement de sortie.
        unsafe {
            let description = controle.ressource.GetDesc();
            device.GetCopyableFootprints(
                &description,
                0,
                1,
                0,
                Some(&mut empreinte),
                None,
                None,
                Some(&mut taille_relecture),
            );
        }
        let relecture = reserver(
            &device,
            D3D12_HEAP_TYPE_READBACK,
            &description_tampon(taille_relecture),
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
        )?;

        let table_ombre = self.table(&device, &[(Some(&ombre.ressource), DXGI_FORMAT_R32_FLOAT)])?;
        let table_occlusion = self.table(&device, &[(Some(&normales.ressource), FORMAT_NORMALES)])?;
        let mut tables_reduction = Vec::with_capacity(halo.len());
        let mut tables_agrandissement = Vec::with_capacity(halo.len());
        let mut source = (&hdr.ressource, FORMAT_HDR);
        for niveau in &halo {
            tables_reduction.push(self.table(&device, &[(Some(source.0), source.1)])?);
            tables_agrandissement.push(self.table(&device, &[(Some(&niveau.ressource), FORMAT_HALO)])?);
            source = (&niveau.ressource, FORMAT_HALO);
        }
        let table_finale = self.table(
            &device,
            &[
                (Some(&hdr.ressource), FORMAT_HDR),
                (occlusion.as_ref().map(|t| &t.ressource), FORMAT_OCCLUSION),
                (halo.first().map(|t| &t.ressource), FORMAT_HALO),
            ],
        )?;

        self.cibles = Some(Cibles {
            hdr,
            normales,
            profondeur,
            ombre,
            occlusion,
            halo,
            controle,
            relecture,
            empreinte,
            taille_relecture,
            table_ombre,
            table_occlusion,
            table_finale,
            tables_reduction,
            tables_agrandissement,
        });
        Ok(())
    }

    /// Écrit les constantes de l'instant `temps` dans le tampon `rang` et rend son adresse sur la carte.
    fn constantes(&self, rang: usize, temps: f32) -> Resultat<u64> {
        let tampon = self
            .constantes
            .get(rang)
            .ok_or("Tampon de constantes introuvable.")?;
        let proportion = self.largeur as f32 / self.hauteur.max(1) as f32;
        ecrire(tampon, &scene::constantes(&self.prereglage, temps, proportion))?;
        // SAFETY : lecture de l'adresse d'un tampon valide.
        Ok(unsafe { tampon.GetGPUVirtualAddress() })
    }

    /// Dessine une image à l'écran. `temps` est l'instant de la scène, `avancement` la barre du bas (0 à 1).
    ///
    /// # Errors
    /// Le pilote a lâché.
    pub fn dessiner(&mut self, appareil: &mut Appareil, temps: f32, avancement: f32) -> Resultat<()> {
        let (liste, tampon, vue) = appareil.commencer_image()?;
        let adresse = self.constantes(appareil.rang(), temps)?;
        self.scene(&liste, adresse)?;

        transition(
            &liste,
            &tampon,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let (x, y, largeur, hauteur) =
            scene::cadrer((self.largeur, self.hauteur), (appareil.largeur, appareil.hauteur));
        let cadre = D3D12_VIEWPORT {
            TopLeftX: x,
            TopLeftY: y,
            Width: largeur,
            Height: hauteur,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        // SAFETY : la vue du tampon courant est valide pendant l'enregistrement.
        unsafe {
            liste.OMSetRenderTargets(1, Some(&vue), false, None);
            liste.ClearRenderTargetView(vue, &[0.0, 0.0, 0.0, 1.0], None);
        }
        self.finale(
            &liste,
            &self.passes.finale,
            cadre,
            rectangle(appareil.largeur, appareil.hauteur),
            avancement,
        )?;
        transition(
            &liste,
            &tampon,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PRESENT,
        );
        appareil.finir_image()
    }

    /// Calcule l'image de contrôle à la définition interne et la relit : pixels RGBA, ligne après ligne. Attend la
    /// carte avant et après, hors mesure.
    ///
    /// # Errors
    /// La carte ne répond plus.
    pub fn image_de_controle(&mut self, appareil: &mut Appareil) -> Resultat<Vec<u8>> {
        appareil.attendre_la_carte()?;
        // La carte est au repos : n'importe quel tampon de constantes peut servir.
        let adresse = self.constantes(0, INSTANT_DE_CONTROLE)?;
        let liste = self.liste_controle.clone();
        // SAFETY : la carte a fini avec cet allocateur.
        unsafe {
            self.allocateur_controle.Reset().pendant("l'image de contrôle")?;
            liste
                .Reset(&self.allocateur_controle, None)
                .pendant("l'image de contrôle")?;
        }
        self.scene(&liste, adresse)?;

        let cibles = self.cibles.as_mut().ok_or("Le rendu n'est pas configuré.")?;
        cibles.controle.passer(&liste, D3D12_RESOURCE_STATE_RENDER_TARGET);
        let vue = cibles.controle.vue;
        let (cadre, ciseaux) = cibles.controle.cadre();
        // SAFETY : vue de la texture de contrôle, à l'état de cible.
        unsafe { liste.OMSetRenderTargets(1, Some(&vue), false, None) };
        self.finale(&liste, &self.passes.controle, cadre, ciseaux, 0.0)?;

        let cibles = self.cibles.as_mut().ok_or("Le rendu n'est pas configuré.")?;
        cibles.controle.passer(&liste, D3D12_RESOURCE_STATE_COPY_SOURCE);
        let vers = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY : emprunt sans référence ; la structure ne survit pas à la ressource.
            pResource: unsafe { std::mem::transmute_copy(&cibles.relecture) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: cibles.empreinte,
            },
        };
        let de = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY : idem.
            pResource: unsafe { std::mem::transmute_copy(&cibles.controle.ressource) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY : l'empreinte vient de la description de la texture copiée.
        unsafe { liste.CopyTextureRegion(&vers, 0, 0, 0, &de, None) };
        cibles
            .controle
            .passer(&liste, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        appareil.executer(&liste)?;
        relire(cibles, self.largeur, self.hauteur)
    }

    /// Ombres, scène et effets. Laisse la signature des effets en place pour l'image finale.
    fn scene(&mut self, liste: &ID3D12GraphicsCommandList, constantes: u64) -> Resultat<()> {
        let cibles = self.cibles.as_mut().ok_or("Le rendu n'est pas configuré.")?;
        let terrain = self.terrain.as_ref().ok_or("Le terrain n'est pas prêt.")?;
        let objets = Objets {
            sommets: &self.sommets,
            indices: &self.indices,
            nombre: self.prereglage.objets(),
        };
        // SAFETY : le tas visible vit aussi longtemps que le rendu.
        unsafe {
            liste.SetDescriptorHeaps(&[Some(self.srv.tas.clone())]);
            liste.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }

        // 1. Ombres du soleil
        cibles.ombre.passer(liste, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        let ombre = cibles.ombre.vue;
        let (cadre, ciseaux) = cibles.ombre.cadre();
        // SAFETY : cible de profondeur à l'état d'écriture ; signature et constantes valides.
        unsafe {
            liste.OMSetRenderTargets(0, None, false, Some(&ombre));
            liste.ClearDepthStencilView(ombre, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
            liste.RSSetViewports(&[cadre]);
            liste.RSSetScissorRects(&[ciseaux]);
            liste.SetGraphicsRootSignature(&self.racine_scene);
            liste.SetGraphicsRootConstantBufferView(0, constantes);
            liste.SetGraphicsRoot32BitConstant(1, 1, 0);
        }
        dessiner_terrain(liste, &self.passes.ombre_terrain, terrain);
        dessiner_objets(liste, &self.passes.ombre_objets, &objets);
        cibles
            .ombre
            .passer(liste, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);

        // 2. Scène
        cibles.hdr.passer(liste, D3D12_RESOURCE_STATE_RENDER_TARGET);
        cibles.normales.passer(liste, D3D12_RESOURCE_STATE_RENDER_TARGET);
        let couleurs = [cibles.hdr.vue, cibles.normales.vue];
        let profondeur = cibles.profondeur.vue;
        let (cadre, ciseaux) = cibles.hdr.cadre();
        // SAFETY : deux cibles et une profondeur à l'état d'écriture ; la table d'ombre est lue en shader.
        unsafe {
            liste.OMSetRenderTargets(2, Some(couleurs.as_ptr()), false, Some(&profondeur));
            liste.ClearDepthStencilView(profondeur, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
            liste.RSSetViewports(&[cadre]);
            liste.RSSetScissorRects(&[ciseaux]);
            liste.SetGraphicsRoot32BitConstant(1, 0, 0);
            liste.SetGraphicsRootDescriptorTable(2, self.srv.gpu(cibles.table_ombre));
            liste.SetPipelineState(&self.passes.ciel);
            liste.DrawInstanced(3, 1, 0, 0);
        }
        dessiner_terrain(liste, &self.passes.terrain, terrain);
        dessiner_objets(liste, &self.passes.objets, &objets);
        cibles
            .hdr
            .passer(liste, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        cibles
            .normales
            .passer(liste, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);

        // 3. Effets
        // SAFETY : signature des effets et constantes valides.
        unsafe {
            liste.SetGraphicsRootSignature(&self.racine_effets);
            liste.SetGraphicsRootConstantBufferView(0, constantes);
        }
        if let Some(occlusion) = &mut cibles.occlusion {
            let valeurs = Effet {
                echantillons: self.prereglage.ssao,
                force_occlusion: 1.4,
                ..Default::default()
            };
            passe_d_effet(
                liste,
                &self.passes.occlusion,
                occlusion,
                self.srv.gpu(cibles.table_occlusion),
                valeurs,
            );
        }
        let mut source = (cibles.hdr.largeur, cibles.hdr.hauteur);
        for (rang, (niveau, table)) in cibles.halo.iter_mut().zip(&cibles.tables_reduction).enumerate() {
            let valeurs = Effet {
                texel: [1.0 / source.0 as f32, 1.0 / source.1 as f32],
                mode: u32::from(rang == 0),
                ..Default::default()
            };
            passe_d_effet(
                liste,
                &self.passes.reduction,
                niveau,
                self.srv.gpu(*table),
                valeurs,
            );
            source = (niveau.largeur, niveau.hauteur);
        }
        for rang in (1..cibles.halo.len()).rev() {
            let (hauts, bas) = cibles.halo.split_at_mut(rang);
            let (Some(cible), Some(source), Some(table)) = (
                hauts.last_mut(),
                bas.first(),
                cibles.tables_agrandissement.get(rang),
            ) else {
                continue;
            };
            let valeurs = Effet {
                texel: [1.0 / source.largeur as f32, 1.0 / source.hauteur as f32],
                ..Default::default()
            };
            passe_d_effet(
                liste,
                &self.passes.agrandissement,
                cible,
                self.srv.gpu(*table),
                valeurs,
            );
        }
        Ok(())
    }

    /// L'image finale (courbe de tons et barre d'avancement) dans la cible déjà en place.
    fn finale(
        &self,
        liste: &ID3D12GraphicsCommandList,
        passe: &ID3D12PipelineState,
        cadre: D3D12_VIEWPORT,
        ciseaux: RECT,
        avancement: f32,
    ) -> Resultat<()> {
        let cibles = self.cibles.as_ref().ok_or("Le rendu n'est pas configuré.")?;
        let mots = Effet {
            avancement: avancement.clamp(0.0, 1.0),
            force_halo: 0.08,
            exposition: 1.0,
            mode: u32::from(cibles.occlusion.is_some()) | if cibles.halo.is_empty() { 0 } else { 2 },
            ..Default::default()
        }
        .mots();
        // SAFETY : huit mots pour les huit constantes de la signature ; table des textures lues.
        unsafe {
            liste.RSSetViewports(&[cadre]);
            liste.RSSetScissorRects(&[ciseaux]);
            liste.SetPipelineState(passe);
            liste.SetGraphicsRootDescriptorTable(1, self.srv.gpu(cibles.table_finale));
            liste.SetGraphicsRoot32BitConstants(2, 8, mots.as_ptr().cast(), 0);
            liste.DrawInstanced(3, 1, 0, 0);
        }
        Ok(())
    }
}

fn description_texture(
    format: DXGI_FORMAT,
    largeur: u32,
    hauteur: u32,
    drapeaux: D3D12_RESOURCE_FLAGS,
) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(largeur),
        Height: hauteur,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: drapeaux,
        ..Default::default()
    }
}

struct Objets<'a> {
    sommets: &'a ID3D12Resource,
    indices: &'a ID3D12Resource,
    nombre: u32,
}

fn dessiner_terrain(liste: &ID3D12GraphicsCommandList, passe: &ID3D12PipelineState, terrain: &Terrain) {
    // SAFETY : tampon d'indices à `nombre` indices de 32 bits.
    unsafe {
        let vue = D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: terrain.indices.GetGPUVirtualAddress(),
            SizeInBytes: terrain.nombre * 4,
            Format: DXGI_FORMAT_R32_UINT,
        };
        liste.SetPipelineState(passe);
        liste.IASetIndexBuffer(Some(&vue));
        liste.DrawIndexedInstanced(terrain.nombre, 1, 0, 0, 0);
    }
}

fn dessiner_objets(liste: &ID3D12GraphicsCommandList, passe: &ID3D12PipelineState, objets: &Objets<'_>) {
    // SAFETY : le cube a 24 sommets de 24 octets et 36 indices de 16 bits.
    unsafe {
        let sommets = D3D12_VERTEX_BUFFER_VIEW {
            BufferLocation: objets.sommets.GetGPUVirtualAddress(),
            SizeInBytes: 24 * 24,
            StrideInBytes: 24,
        };
        let indices = D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: objets.indices.GetGPUVirtualAddress(),
            SizeInBytes: 36 * 2,
            Format: DXGI_FORMAT_R16_UINT,
        };
        liste.SetPipelineState(passe);
        liste.IASetVertexBuffers(0, Some(&[sommets]));
        liste.IASetIndexBuffer(Some(&indices));
        liste.DrawIndexedInstanced(36, objets.nombre, 0, 0, 0);
    }
}

fn passe_d_effet(
    liste: &ID3D12GraphicsCommandList,
    passe: &ID3D12PipelineState,
    cible: &mut Texture,
    table: D3D12_GPU_DESCRIPTOR_HANDLE,
    valeurs: Effet,
) {
    cible.passer(liste, D3D12_RESOURCE_STATE_RENDER_TARGET);
    let vue = cible.vue;
    let (cadre, ciseaux) = cible.cadre();
    let mots = valeurs.mots();
    // SAFETY : cible à l'état d'écriture, huit constantes, table des textures lues.
    unsafe {
        liste.OMSetRenderTargets(1, Some(&vue), false, None);
        liste.RSSetViewports(&[cadre]);
        liste.RSSetScissorRects(&[ciseaux]);
        liste.SetPipelineState(passe);
        liste.SetGraphicsRootDescriptorTable(1, table);
        liste.SetGraphicsRoot32BitConstants(2, 8, mots.as_ptr().cast(), 0);
        liste.DrawInstanced(3, 1, 0, 0);
    }
    cible.passer(liste, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
}

/// Recopie l'image relue, sans l'alignement des lignes de la carte.
fn relire(cibles: &Cibles, largeur: u32, hauteur: u32) -> Resultat<Vec<u8>> {
    let octets_ligne = largeur as usize * 4;
    let pas = cibles.empreinte.Footprint.RowPitch as usize;
    let taille = usize::try_from(cibles.taille_relecture).map_err(|e| e.to_string())?;
    let mut image = Vec::with_capacity(octets_ligne * hauteur as usize);
    let mut adresse = std::ptr::null_mut();
    // SAFETY : tampon de relecture de `taille` octets, cartographié le temps de la copie.
    unsafe {
        cibles
            .relecture
            .Map(0, None, Some(&mut adresse))
            .pendant("la relecture de l'image")?;
        let octets = std::slice::from_raw_parts(adresse.cast::<u8>(), taille);
        for ligne in octets.chunks(pas).take(hauteur as usize) {
            image.extend_from_slice(ligne.get(..octets_ligne).ok_or("Image de contrôle tronquée.")?);
        }
        cibles.relecture.Unmap(0, None);
    }
    Ok(image)
}
