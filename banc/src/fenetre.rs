//! La fenêtre du banc : plein écran sans bordure ou fenêtrée, Échap pour arrêter. Le PC ne se met pas en veille
//! pendant une mesure.

// Tout ce module appelle l'API de fenêtrage de Windows : l'exception `unsafe` vaut pour lui entier, et chaque bloc
// dit ce qui le rend sûr.
#![allow(unsafe_code)]

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetStockObject, HBRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, GetSystemPowerStatus, SYSTEM_POWER_STATUS,
    SetThreadExecutionState,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetForegroundWindow, GetSystemMetrics, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW,
    LoadCursorW, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_KEYDOWN, WM_QUIT, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use crate::appareil::{Pendant, Resultat};

const CLASSE: PCWSTR = w!("AriaBanc");
/// Taille intérieure visée en mode fenêtré.
const FENETRE: (i32, i32) = (1280, 720);

/// La fenêtre du banc, détruite avec elle.
pub struct Fenetre {
    pub poignee: HWND,
    pub largeur: u32,
    pub hauteur: u32,
    pub plein_ecran: bool,
    /// Tenue par-dessus toutes les autres, le temps qu'un clic la mette au premier plan.
    par_dessus: Cell<bool>,
}

/// L'état du PC qui peut fausser une mesure.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contexte {
    /// « secteur » ou « batterie ».
    pub alimentation: String,
    pub economie_energie: bool,
    pub frequence_ecran_hz: u32,
}

/// Lit l'alimentation, l'économiseur d'énergie et la fréquence de l'écran.
#[must_use]
pub fn contexte() -> Contexte {
    let mut courant = SYSTEM_POWER_STATUS::default();
    // SAFETY : structure locale remplie par Windows.
    let lu = unsafe { GetSystemPowerStatus(&mut courant) }.is_ok();
    let mut mode = DEVMODEW {
        dmSize: u16::try_from(size_of::<DEVMODEW>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY : structure locale dont la taille est annoncée ; écran principal.
    let ecran = unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
    Contexte {
        alimentation: if lu && courant.ACLineStatus == 0 {
            "batterie"
        } else {
            "secteur"
        }
        .to_owned(),
        economie_energie: lu && courant.SystemStatusFlag == 1,
        frequence_ecran_hz: if ecran { mode.dmDisplayFrequency } else { 0 },
    }
}

/// Garde le PC et l'écran éveillés tant que le fil du banc vit.
pub fn rester_eveille() {
    // SAFETY : drapeaux constants ; l'état tombe à la fin du fil.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
}

/// Échap et la croix arrêtent la mesure ; la fenêtre n'est détruite qu'après le rendu.
unsafe extern "system" fn procedure(fenetre: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let echap = message == WM_KEYDOWN && w.0 == usize::from(VK_ESCAPE.0);
    if echap || message == WM_CLOSE {
        // SAFETY : poste le message de fin au fil courant.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY : arguments reçus de Windows, rendus tels quels.
    unsafe { DefWindowProcW(fenetre, message, w, l) }
}

impl Fenetre {
    /// Ouvre la fenêtre du banc sur l'écran principal ; `visible` : montrée dès l'ouverture.
    ///
    /// # Errors
    /// Windows refuse la fenêtre.
    pub fn ouvrir(titre: PCWSTR, plein_ecran: bool, visible: bool) -> Resultat<Self> {
        // SAFETY : réglage du processus ; un refus (déjà réglé par le manifeste) est sans conséquence.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY : module de l'exe courant, curseur du système.
        let (module, curseur) = unsafe {
            (
                GetModuleHandleW(None).pendant("l'ouverture de la fenêtre")?,
                LoadCursorW(None, IDC_ARROW).pendant("l'ouverture de la fenêtre")?,
            )
        };
        let classe = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: CLASSE,
            hCursor: curseur,
            // Noire tant que rien n'y est dessiné : elle peut attendre un clic avant la première image.
            // SAFETY : un pinceau du système, qui ne se rend pas.
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            ..Default::default()
        };
        // SAFETY : structure complète, nom de classe constant. Une classe déjà enregistrée n'empêche rien.
        unsafe { RegisterClassW(&classe) };
        // SAFETY : mesures de l'écran principal.
        let ecran = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let (style, x, y, largeur, hauteur) = if plein_ecran {
            (WS_POPUP | WS_VISIBLE, 0, 0, ecran.0, ecran.1)
        } else {
            let (x, y) = ((ecran.0 - FENETRE.0) / 2, (ecran.1 - FENETRE.1) / 2);
            (WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, y, FENETRE.0, FENETRE.1)
        };
        let style = if visible { style } else { style & !WS_VISIBLE };
        // SAFETY : classe enregistrée ci-dessus, chaînes constantes.
        let poignee = unsafe {
            CreateWindowExW(
                Default::default(),
                CLASSE,
                titre,
                style,
                x,
                y,
                largeur,
                hauteur,
                None,
                None,
                Some(module.into()),
                None,
            )
        }
        .pendant("l'ouverture de la fenêtre")?;
        let mut interieur = RECT::default();
        // SAFETY : fenêtre valide, rectangle local.
        unsafe { GetClientRect(poignee, &mut interieur) }.pendant("l'ouverture de la fenêtre")?;
        Ok(Self {
            poignee,
            largeur: u32::try_from(interieur.right - interieur.left)
                .unwrap_or(0)
                .max(1),
            hauteur: u32::try_from(interieur.bottom - interieur.top)
                .unwrap_or(0)
                .max(1),
            plein_ecran,
            par_dessus: Cell::new(false),
        })
    }

    /// Traite les messages en attente ; `false` si l'utilisateur demande l'arrêt.
    #[must_use]
    pub fn traiter_les_messages(&self) -> bool {
        // Au premier plan, elle n'a plus à couvrir les autres : la personne garde la main sur ses fenêtres.
        if self.par_dessus.get() && self.devant() {
            self.tenir_par_dessus(false);
        }
        let mut message = MSG::default();
        // SAFETY : boucle de messages du fil qui a créé la fenêtre.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return false;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        true
    }

    /// La fenêtre est-elle au premier plan ? Sinon le pilote bride ses images.
    #[must_use]
    pub fn devant(&self) -> bool {
        // SAFETY : lecture sans argument.
        unsafe { GetForegroundWindow() == self.poignee }
    }

    pub fn passer_devant(&self) {
        // SAFETY : fenêtre valide ; Windows peut refuser, sans conséquence.
        let _ = unsafe { SetForegroundWindow(self.poignee) };
    }

    /// Retire la fenêtre, en laissant au processus `devant` le droit de passer devant.
    pub fn cacher(&self, devant: u32) {
        if self.par_dessus.get() {
            self.tenir_par_dessus(false);
        }
        // SAFETY : un identifiant de processus ; Windows peut refuser, sans conséquence.
        let _ = unsafe { AllowSetForegroundWindow(devant) };
        // SAFETY : fenêtre valide.
        let _ = unsafe { ShowWindow(self.poignee, SW_HIDE) };
    }

    /// Montre la fenêtre et la met devant. Windows peut le refuser, quand la personne se sert d'une autre fenêtre surtout :
    /// la nôtre reste alors par-dessus, et l'appli ou un clic lui donne le premier plan.
    pub fn montrer(&self) {
        // SAFETY : fenêtre valide.
        let _ = unsafe { ShowWindow(self.poignee, SW_SHOW) };
        self.passer_devant();
        if !self.devant() {
            self.tenir_par_dessus(true);
        }
    }

    fn tenir_par_dessus(&self, oui: bool) {
        let rang = if oui { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY : fenêtre valide ; son rang seul change, sans prendre la main.
        let _ = unsafe {
            SetWindowPos(
                self.poignee,
                Some(rang),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        self.par_dessus.set(oui);
    }
}

impl Drop for Fenetre {
    fn drop(&mut self) {
        // SAFETY : fenêtre créée par ce fil, détruite une fois.
        let _ = unsafe { DestroyWindow(self.poignee) };
    }
}
