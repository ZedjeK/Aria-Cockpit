//! Accès minimal à CUDA par `nvcuda.dll`, installée avec le pilote NVIDIA, sans kit de développement. Le noyau est du
//! PTX en texte (`noyaux/tensor.ptx`), compilé par le pilote au chargement : il vaut pour toutes les générations.
//!
//! La bibliothèque est chargée depuis `System32` seulement : l'appli tourne en administrateur, une DLL posée à côté
//! de l'exe ne doit pas être prise. Un contexte CUDA appartient au fil qui l'a créé : [`Contexte`] ne change pas de fil.

use std::collections::BTreeSet;
use std::ffi::{CStr, c_char, c_void};
use std::fmt;
use std::marker::PhantomData;
use std::ptr;
use std::time::{Duration, Instant};

use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

use crate::tensor;

/// Le noyau des cœurs Tensor.
const NOYAU: &str = include_str!("../noyaux/tensor.ptx");
const ENTREE: &CStr = c"tensor_int8";

/// Première capacité de calcul avec des cœurs Tensor INT8 (Turing, RTX 20).
const CAPACITE_MINIMALE: i32 = 75;

const ATTRIBUT_MULTIPROCESSEURS: i32 = 16;
const ATTRIBUT_CAPACITE_MAJEURE: i32 = 75;
const ATTRIBUT_CAPACITE_MINEURE: i32 = 76;
const OPTION_ERREURS: i32 = 5;
const OPTION_TAILLE_ERREURS: i32 = 6;
const AUCUNE_CARTE: i32 = 100;

const FILS_PAR_BLOC: u32 = 128;
const BLOCS_PAR_MULTIPROCESSEUR: u32 = 8;
const LANCEMENTS_EN_FILE: usize = 4;
const DUREE_VISEE: Duration = Duration::from_millis(60);

/// Pourquoi le test n'a pas donné de résultat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erreur {
    /// Le test est impossible sur ce PC : le contrôle est « non testé », jamais « instable ».
    Indisponible(String),
    /// La carte ou le pilote a refusé en cours de route.
    Echec { pendant: &'static str, detail: String },
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Indisponible(raison) => f.write_str(raison),
            Self::Echec { pendant, detail } => write!(f, "échec pendant {pendant} : {detail}"),
        }
    }
}

impl std::error::Error for Erreur {}

type Poignee = *mut c_void;

macro_rules! fonctions {
    ($($champ:ident = $nom:literal ( $($type:ty),* );)*) => {
        /// Les fonctions de `nvcuda.dll` dont le banc se sert.
        struct Api {
            $($champ: unsafe extern "system" fn($($type),*) -> i32,)*
        }

        impl Api {
            #[allow(unsafe_code)]
            fn charger() -> Result<Self, Erreur> {
                // SAFETY : nom constant, recherche limitée à System32 ; la bibliothèque reste chargée jusqu'à la
                // fin du processus, donc les pointeurs de fonction restent valides.
                let module = unsafe { LoadLibraryExW(w!("nvcuda.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                    .map_err(|_| Erreur::Indisponible("nvcuda.dll est absente : le pilote NVIDIA est incomplet.".to_owned()))?;
                Ok(Self {
                    $($champ: {
                        // SAFETY : nom terminé par un zéro, module chargé ci-dessus.
                        let adresse = unsafe { GetProcAddress(module, PCSTR(concat!($nom, "\0").as_ptr())) }
                            .ok_or_else(|| Erreur::Indisponible(format!("le pilote NVIDIA n'offre pas {}.", $nom)))?;
                        // SAFETY : la signature est celle que l'API CUDA documente pour ce nom.
                        unsafe {
                            std::mem::transmute::<
                                unsafe extern "system" fn() -> isize,
                                unsafe extern "system" fn($($type),*) -> i32,
                            >(adresse)
                        }
                    },)*
                })
            }
        }
    };
}

fonctions! {
    init = "cuInit"(u32);
    nombre_de_cartes = "cuDeviceGetCount"(*mut i32);
    carte = "cuDeviceGet"(*mut i32, i32);
    nom_de_carte = "cuDeviceGetName"(*mut u8, i32, i32);
    attribut = "cuDeviceGetAttribute"(*mut i32, i32, i32);
    luid = "cuDeviceGetLuid"(*mut u8, *mut u32, i32);
    creer_contexte = "cuCtxCreate_v2"(*mut Poignee, u32, i32);
    detruire_contexte = "cuCtxDestroy_v2"(Poignee);
    synchroniser = "cuCtxSynchronize"();
    charger_module = "cuModuleLoadDataEx"(*mut Poignee, *const u8, u32, *mut i32, *mut *mut c_void);
    fonction = "cuModuleGetFunction"(*mut Poignee, Poignee, *const c_char);
    decharger_module = "cuModuleUnload"(Poignee);
    reserver = "cuMemAlloc_v2"(*mut u64, usize);
    liberer = "cuMemFree_v2"(u64);
    envoyer = "cuMemcpyHtoD_v2"(u64, *const c_void, usize);
    relire = "cuMemcpyDtoH_v2"(*mut c_void, u64, usize);
    lancer = "cuLaunchKernel"(Poignee, u32, u32, u32, u32, u32, u32, u32, Poignee, *mut *mut c_void, *mut *mut c_void);
    texte_erreur = "cuGetErrorString"(i32, *mut *const c_char);
}

impl Api {
    #[allow(unsafe_code)]
    fn decrire(&self, code: i32) -> String {
        let mut texte: *const c_char = ptr::null();
        // SAFETY : CUDA écrit un pointeur vers une chaîne statique.
        let trouve = unsafe { (self.texte_erreur)(code, &raw mut texte) } == 0 && !texte.is_null();
        let nom = if trouve {
            // SAFETY : chaîne statique terminée par un zéro, rendue par CUDA.
            unsafe { CStr::from_ptr(texte) }.to_string_lossy().into_owned()
        } else {
            "erreur inconnue".to_owned()
        };
        format!("{nom}, code {code}")
    }

    fn verifier(&self, code: i32, pendant: &'static str) -> Result<(), Erreur> {
        if code == 0 {
            Ok(())
        } else {
            Err(Erreur::Echec {
                pendant,
                detail: self.decrire(code),
            })
        }
    }
}

/// Un contexte CUDA ouvert sur une carte à cœurs Tensor. Tout ce qu'il a réservé est rendu à sa fermeture.
pub struct Contexte {
    api: Api,
    contexte: Poignee,
    reservations: Vec<u64>,
    modules: Vec<Poignee>,
    nom: String,
    capacite: i32,
    multiprocesseurs: u32,
    // Un contexte reste sur son fil.
    _fil: PhantomData<*const ()>,
}

impl Contexte {
    /// Ouvre un contexte sur la carte dont le LUID est donné (celle du rendu), ou sur la seule carte CUDA du PC.
    ///
    /// # Errors
    /// [`Erreur::Indisponible`] si ce PC ne peut pas faire le test (pas de carte NVIDIA, trop ancienne) ;
    /// [`Erreur::Echec`] si le pilote refuse d'ouvrir le contexte.
    #[allow(unsafe_code)]
    pub fn ouvrir(luid_voulu: Option<[u8; 8]>) -> Result<Self, Erreur> {
        let api = Api::charger()?;
        let aucune = || {
            Erreur::Indisponible(
                "aucune carte NVIDIA compatible CUDA n'est visible par le pilote.".to_owned(),
            )
        };
        // SAFETY : appel sans pointeur.
        let code = unsafe { (api.init)(0) };
        if code == AUCUNE_CARTE {
            return Err(aucune());
        }
        if code != 0 {
            return Err(Erreur::Indisponible(format!(
                "le pilote refuse d'initialiser CUDA ({}).",
                api.decrire(code)
            )));
        }
        let mut nombre = 0;
        // SAFETY : pointeur vers un entier local.
        if unsafe { (api.nombre_de_cartes)(&raw mut nombre) } != 0 || nombre < 1 {
            return Err(aucune());
        }
        let carte_numero = |rang: i32| {
            let mut carte = 0;
            // SAFETY : pointeur vers un entier local.
            (unsafe { (api.carte)(&raw mut carte, rang) } == 0).then_some(carte)
        };
        let par_luid = luid_voulu.and_then(|voulu| {
            (0..nombre).filter_map(carte_numero).find(|carte| {
                let mut luid = [0_u8; 8];
                let mut noeuds = 0;
                // SAFETY : CUDA écrit 8 octets dans `luid` et un entier dans `noeuds`.
                unsafe { (api.luid)(luid.as_mut_ptr(), &raw mut noeuds, *carte) == 0 && luid == voulu }
            })
        });
        // Sans correspondance de LUID, une seule carte CUDA ne laisse pas de doute.
        let carte = par_luid
            .or_else(|| (nombre == 1).then(|| carte_numero(0)).flatten())
            .ok_or_else(|| {
                Erreur::Indisponible(
                    "aucune carte CUDA ne correspond à la carte testée par le banc.".to_owned(),
                )
            })?;

        let mut nom = [0_u8; 256];
        // SAFETY : la taille passée est celle du tampon.
        let _ = unsafe { (api.nom_de_carte)(nom.as_mut_ptr(), 256, carte) };
        let lire = |attribut: i32| {
            let mut valeur = 0;
            // SAFETY : pointeur vers un entier local.
            let code = unsafe { (api.attribut)(&raw mut valeur, attribut, carte) };
            api.verifier(code, "la lecture de la carte").map(|()| valeur)
        };
        let (majeure, mineure) = (lire(ATTRIBUT_CAPACITE_MAJEURE)?, lire(ATTRIBUT_CAPACITE_MINEURE)?);
        let capacite = majeure * 10 + mineure;
        if capacite < CAPACITE_MINIMALE {
            return Err(Erreur::Indisponible(format!(
                "capacité de calcul {majeure}.{mineure} : les cœurs Tensor INT8 commencent avec Turing (RTX 20, 7.5)."
            )));
        }
        let multiprocesseurs = u32::try_from(lire(ATTRIBUT_MULTIPROCESSEURS)?).unwrap_or(0);
        let nom = CStr::from_bytes_until_nul(&nom)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut contexte: Poignee = ptr::null_mut();
        // SAFETY : pointeur vers une poignée locale.
        let code = unsafe { (api.creer_contexte)(&raw mut contexte, 0, carte) };
        api.verifier(code, "la création du contexte CUDA")?;
        Ok(Self {
            api,
            contexte,
            reservations: Vec::new(),
            modules: Vec::new(),
            nom,
            capacite,
            multiprocesseurs,
            _fil: PhantomData,
        })
    }

    /// Le nom de la carte, tel que le pilote le donne.
    #[must_use]
    pub fn nom(&self) -> &str {
        &self.nom
    }

    /// La capacité de calcul, en dixièmes (89 pour 8.9).
    #[must_use]
    pub fn capacite(&self) -> i32 {
        self.capacite
    }

    /// Compile le noyau. Un refus du compilateur du pilote est un problème de compatibilité, pas une instabilité.
    #[allow(unsafe_code)]
    fn charger_noyau(&mut self) -> Result<Poignee, Erreur> {
        let image = image_du_noyau(NOYAU);
        let mut erreurs = [0_u8; 4096];
        let mut options = [OPTION_ERREURS, OPTION_TAILLE_ERREURS];
        let mut valeurs: [*mut c_void; 2] = [erreurs.as_mut_ptr().cast(), ptr::without_provenance_mut(4096)];
        let mut module: Poignee = ptr::null_mut();
        // SAFETY : image terminée par un zéro ; deux options, deux valeurs ; le tampon d'erreurs vit pendant l'appel.
        let code = unsafe {
            (self.api.charger_module)(
                &raw mut module,
                image.as_ptr(),
                2,
                options.as_mut_ptr(),
                valeurs.as_mut_ptr(),
            )
        };
        if code != 0 {
            let detail = CStr::from_bytes_until_nul(&erreurs)
                .map(|e| e.to_string_lossy().trim().to_owned())
                .unwrap_or_default();
            return Err(Erreur::Indisponible(format!(
                "le pilote n'a pas pu compiler le noyau des cœurs Tensor ({} {detail}).",
                self.api.decrire(code)
            )));
        }
        self.modules.push(module);
        let mut fonction: Poignee = ptr::null_mut();
        // SAFETY : module chargé, nom terminé par un zéro.
        let code = unsafe { (self.api.fonction)(&raw mut fonction, module, ENTREE.as_ptr()) };
        self.api.verifier(code, "la recherche du noyau")?;
        Ok(fonction)
    }

    #[allow(unsafe_code)]
    fn reserver(&mut self, octets: usize) -> Result<u64, Erreur> {
        let mut adresse = 0_u64;
        // SAFETY : pointeur vers un entier local.
        let code = unsafe { (self.api.reserver)(&raw mut adresse, octets) };
        self.api
            .verifier(code, "la réservation de mémoire sur la carte")?;
        self.reservations.push(adresse);
        Ok(adresse)
    }

    #[allow(unsafe_code)]
    fn envoyer(&self, vers: u64, donnees: &[i8]) -> Result<(), Erreur> {
        // SAFETY : la taille passée est celle de la tranche.
        let code = unsafe { (self.api.envoyer)(vers, donnees.as_ptr().cast(), donnees.len()) };
        self.api.verifier(code, "l'envoi des données à la carte")
    }

    #[allow(unsafe_code)]
    fn relire(&self, de: u64, vers: &mut [i32]) -> Result<(), Erreur> {
        // SAFETY : la taille passée est celle de la tranche, que CUDA remplit en entier.
        let code = unsafe { (self.api.relire)(vers.as_mut_ptr().cast(), de, std::mem::size_of_val(vers)) };
        self.api.verifier(code, "la relecture des résultats")
    }

    /// Lance le noyau : `tensor_int8(pool_a, pool_b, out, seg_iters, segments)`.
    #[allow(unsafe_code)]
    fn lancer(&self, noyau: Poignee, blocs: u32, mut arguments: Arguments) -> Result<(), Erreur> {
        let mut pointeurs: [*mut c_void; 5] = [
            (&raw mut arguments.a).cast(),
            (&raw mut arguments.b).cast(),
            (&raw mut arguments.sortie).cast(),
            (&raw mut arguments.iterations).cast(),
            (&raw mut arguments.segments).cast(),
        ];
        // SAFETY : cinq pointeurs vers les cinq paramètres du noyau, dans son ordre ; CUDA les copie pendant l'appel.
        let code = unsafe {
            (self.api.lancer)(
                noyau,
                blocs,
                1,
                1,
                FILS_PAR_BLOC,
                1,
                1,
                0,
                ptr::null_mut(),
                pointeurs.as_mut_ptr(),
                ptr::null_mut(),
            )
        };
        self.api.verifier(code, "le lancement du noyau")
    }

    /// Attend la fin de tout ce qui a été lancé. Une erreur ici veut presque toujours dire que la carte a fauté ou
    /// que le pilote a lâché.
    #[allow(unsafe_code)]
    fn synchroniser(&self) -> Result<(), Erreur> {
        // SAFETY : appel sans pointeur.
        let code = unsafe { (self.api.synchroniser)() };
        self.api.verifier(code, "l'exécution sur la carte")
    }
}

impl Drop for Contexte {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY : chaque adresse, module et contexte vient de CUDA et n'est rendu qu'ici, une fois.
        unsafe {
            for adresse in &self.reservations {
                let _ = (self.api.liberer)(*adresse);
            }
            for module in &self.modules {
                let _ = (self.api.decharger_module)(*module);
            }
            let _ = (self.api.detruire_contexte)(self.contexte);
        }
    }
}

/// Le PTX tel que le compilateur du pilote l'accepte : ASCII seul (un accent, même en commentaire, le fait
/// refuser), fins de ligne `\n` quelle que soit l'extraction du dépôt, et le zéro final.
fn image_du_noyau(ptx: &str) -> Vec<u8> {
    ptx.chars()
        .filter(|c| *c != '\r')
        .map(|c| u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'?'))
        .chain([0])
        .collect()
}

/// Les paramètres du noyau.
#[derive(Clone, Copy)]
struct Arguments {
    a: u64,
    b: u64,
    sortie: u64,
    iterations: u32,
    segments: u32,
}

/// Le bilan du test des cœurs Tensor.
#[derive(Debug, Clone, Default)]
pub struct Bilan {
    /// Lancements dont les résultats ont été relus et comparés.
    pub executions: u64,
    pub elements_verifies: u64,
    pub elements_faux: u64,
    /// Écarts des premiers lancements fautifs.
    pub premiers: Vec<tensor::Ecart>,
    /// Les warps qui ont donné au moins un résultat faux : toujours les mêmes, ou au hasard.
    pub warps_fautifs: BTreeSet<usize>,
    /// L'auto-contrôle a-t-il vu tous les résultats d'une faute faite exprès ? `None` s'il n'était pas demandé.
    pub faute_vue: Option<bool>,
    /// Débit médian, en milliers de milliards d'opérations INT8 par seconde : une information, pas un verdict.
    pub tops_median: f64,
}

/// Fait travailler les cœurs Tensor tant que `continuer` le dit, et vérifie chaque résultat. Avec `auto_controle`, un
/// lancement est d'abord fait avec un segment de plus : tous ses résultats doivent différer. `bilan` garde ce qui a été
/// fait si la carte lâche en route.
///
/// # Errors
/// Le pilote refuse le noyau, ou la carte faute pendant le calcul.
pub fn tester_tensor(
    contexte: &mut Contexte,
    auto_controle: bool,
    bilan: &mut Bilan,
    mut continuer: impl FnMut() -> bool,
) -> Result<(), Erreur> {
    let reservoir = tensor::Reservoir::nouveau();
    let totaux = reservoir.totaux();
    let noyau = contexte.charger_noyau()?;
    let a = contexte.reserver(reservoir.a.len())?;
    let b = contexte.reserver(reservoir.b.len())?;
    contexte.envoyer(a, &reservoir.a)?;
    contexte.envoyer(b, &reservoir.b)?;

    let blocs = contexte
        .multiprocesseurs
        .saturating_mul(BLOCS_PAR_MULTIPROCESSEUR);
    // Un warp réunit 32 fils.
    let warps = usize::try_from(blocs.saturating_mul(FILS_PAR_BLOC) / 32).unwrap_or(0);
    let par_lancement = warps * tensor::ELEMENTS;
    let mut sorties = [0_u64; LANCEMENTS_EN_FILE];
    for sortie in &mut sorties {
        *sortie = contexte.reserver(par_lancement * 4)?;
    }
    let [premiere, ..] = sorties;
    let mut obtenus = vec![0_i32; par_lancement];
    let arguments = |sortie: u64, segments: u32| Arguments {
        a,
        b,
        sortie,
        iterations: tensor::ITERATIONS,
        segments,
    };

    // Étalonnage : un lancement pour réveiller le pilote, puis quatre segments mesurés ; on vise 60 ms par lancement.
    contexte.lancer(noyau, blocs, arguments(premiere, 1))?;
    contexte.synchroniser()?;
    let depart = Instant::now();
    contexte.lancer(noyau, blocs, arguments(premiere, 4))?;
    contexte.synchroniser()?;
    let par_segment = (depart.elapsed().as_secs_f64() / 4.0).max(1e-5);
    // `as` borne un flottant à l'intervalle de l'entier, déjà serré ici entre 1 et 4096.
    let segments = (DUREE_VISEE.as_secs_f64() / par_segment).clamp(1.0, 4096.0) as u32;
    let attendus = tensor::attendus(&totaux, segments);

    let par_lancement_u64 = u64::try_from(par_lancement).unwrap_or(0);
    if auto_controle {
        contexte.lancer(noyau, blocs, arguments(premiere, segments + 1))?;
        contexte.synchroniser()?;
        contexte.relire(premiere, &mut obtenus)?;
        let faute = tensor::comparer(&obtenus, &attendus);
        bilan.faute_vue = Some(faute.warps_fautifs.len() == warps);
    }

    let mut debits = Vec::new();
    while continuer() {
        let tour = Instant::now();
        for sortie in sorties {
            contexte.lancer(noyau, blocs, arguments(sortie, segments))?;
        }
        contexte.synchroniser()?;
        let secondes = tour.elapsed().as_secs_f64();
        // 4096 multiplications-accumulations par tuile (16 × 16 × 16), soit 8192 opérations.
        let operations = 8192.0
            * warps as f64
            * f64::from(segments)
            * f64::from(tensor::ITERATIONS)
            * LANCEMENTS_EN_FILE as f64;
        debits.push(operations / secondes / 1e12);
        for sortie in sorties {
            contexte.relire(sortie, &mut obtenus)?;
            let ecarts = tensor::comparer(&obtenus, &attendus);
            bilan.elements_faux += ecarts.elements_faux;
            bilan.warps_fautifs.extend(ecarts.warps_fautifs);
            let place = 16_usize.saturating_sub(bilan.premiers.len());
            bilan.premiers.extend(ecarts.premiers.into_iter().take(place));
            bilan.executions += 1;
            bilan.elements_verifies += par_lancement_u64;
        }
    }
    debits.sort_by(f64::total_cmp);
    bilan.tops_median = debits.get(debits.len() / 2).copied().unwrap_or(0.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_noyau_est_donne_au_pilote_en_ascii_termine_par_un_zero() {
        assert_eq!(image_du_noyau("// é\r\nret;"), b"// ?\nret;\0");
        let image = image_du_noyau(NOYAU);
        assert!(image.is_ascii() && !image.contains(&b'\r'));
        assert_eq!(image.iter().filter(|o| **o == 0).count(), 1);
    }

    /// Essai sur la vraie carte : `cargo test -p aria-banc --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "demande une carte NVIDIA et fait travailler ses cœurs Tensor quelques secondes"]
    fn les_coeurs_tensor_de_la_carte_calculent_juste() {
        let mut contexte = Contexte::ouvrir(None).unwrap();
        println!("{} (capacité {})", contexte.nom(), contexte.capacite());
        let depart = Instant::now();
        let mut bilan = Bilan::default();
        tester_tensor(&mut contexte, true, &mut bilan, || {
            depart.elapsed() < Duration::from_secs(5)
        })
        .unwrap();
        println!("{bilan:?}");
        assert_eq!(bilan.faute_vue, Some(true), "la faute faite exprès doit être vue");
        assert!(bilan.executions >= 4);
        assert_eq!(bilan.elements_faux, 0);
    }
}
