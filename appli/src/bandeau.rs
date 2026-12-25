//! Le bandeau de l'assistant : en haut de l'écran principal, par-dessus le banc d'essai, ce qui se passe et le chrono de
//! la mesure. Il ne prend ni le clavier ni les clics, pour ne jamais prendre au banc le premier plan. Il informe, il ne
//! bloque rien.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

struct Affichage {
    titre: &'static str,
    detail: String,
    /// La fin prévue de la mesure en cours.
    fin: Option<Instant>,
    /// Une question attend : inutile de la rappeler à qui regarde déjà l'appli.
    sauf_devant_l_appli: bool,
}

static AFFICHAGE: Mutex<Option<Affichage>> = Mutex::new(None);
static FENETRE_OUVERTE: AtomicBool = AtomicBool::new(false);

fn affichage() -> MutexGuard<'static, Option<Affichage>> {
    AFFICHAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn montrer(nouveau: Affichage) {
    *affichage() = Some(nouveau);
    // La fenêtre s'ouvre à la première demande et reste, cachée quand il n'y a rien à dire.
    if !FENETRE_OUVERTE.swap(true, Ordering::SeqCst) {
        #[cfg(windows)]
        std::thread::spawn(fenetre::tenir);
    }
}

pub const ASSISTANT: &str = "Assistant en cours : ne touche à rien";
pub const ESSAI: &str = "Test du banc d'essai : ne touche à rien";

/// Windows a refusé le premier plan au banc : un clic le lui donne, et la mesure part.
pub fn clic() {
    montrer(Affichage {
        titre: "Clique sur cet écran pour lancer la mesure",
        detail: "Tu te servais d'une autre fenêtre : le banc doit passer devant elle".to_owned(),
        fin: None,
        sauf_devant_l_appli: false,
    });
}

/// Une mesure commence : l'étape et sa durée. Hors rendu, la page de l'appli dit déjà tout : le bandeau ne sert qu'à
/// qui regarde ailleurs.
pub fn mesure(titre: &'static str, etape: &str, secondes: u64, rendu: bool) {
    montrer(Affichage {
        titre,
        detail: etape.to_owned(),
        fin: Some(Instant::now() + Duration::from_secs(secondes)),
        sauf_devant_l_appli: !rendu,
    });
}

/// L'assistant attend la personne : une question, ou son résultat à la fin.
pub fn attente(fini: bool) {
    let (titre, detail) = if fini {
        ("Assistant terminé", "Va voir le résultat dans Aria Cockpit")
    } else {
        (
            "Aria attend ta réponse",
            "Dans Aria Cockpit : Réglage GPU, puis Assistant",
        )
    };
    montrer(Affichage {
        titre,
        detail: detail.to_owned(),
        fin: None,
        sauf_devant_l_appli: true,
    });
}

pub fn cacher() {
    *affichage() = None;
}

/// « 1:23 ».
fn chrono(secondes: u64) -> String {
    format!("{}:{:02}", secondes / 60, secondes % 60)
}

/// La seconde ligne : l'étape et, pendant une mesure, ce qu'il en reste et comment l'arrêter.
fn seconde_ligne(detail: &str, fin: Option<Instant>, maintenant: Instant) -> String {
    let Some(fin) = fin else {
        return detail.to_owned();
    };
    // À la seconde supérieure, pour ne pas afficher 0:00 alors qu'il reste un instant.
    let reste = fin
        .saturating_duration_since(maintenant)
        .as_millis()
        .div_ceil(1000);
    let reste = match u64::try_from(reste).unwrap_or(u64::MAX) {
        0 => "fin dans un instant".to_owned(),
        s => format!("{} restantes", chrono(s)),
    };
    format!("{detail}  ·  {reste}  ·  Échap arrête la mesure")
}

#[cfg(windows)]
mod fenetre {
    // Tout ce module dessine avec Windows : l'exception `unsafe` vaut pour lui entier, chaque bloc dit ce qui le rend
    // sûr.
    #![allow(unsafe_code)]

    use std::time::Instant;

    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
        DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
        EndPaint, FillRect, HDC, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SelectObject, SetBkMode,
        SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetForegroundWindow, GetMessageW,
        GetSystemMetrics, GetWindowThreadProcessId, HWND_TOPMOST, LWA_ALPHA, MSG, RegisterClassW,
        SM_CXSCREEN, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer,
        SetWindowPos, ShowWindow, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::{PCWSTR, w};

    use super::{affichage, seconde_ligne};

    /// En points à 96 ppp.
    const LARGEUR: i32 = 760;
    const HAUTEUR: i32 = 68;

    /// Les couleurs du thème, au format 0x00BBVVRR de Windows.
    const FOND: COLORREF = COLORREF(0x0022_150B);
    const CYAN: COLORREF = COLORREF(0x00FF_F25E);
    const TEXTE: COLORREF = COLORREF(0x00FF_F4E6);

    fn echelle(hwnd: HWND, points: i32) -> i32 {
        // SAFETY : fenêtre valide.
        let ppp = unsafe { GetDpiForWindow(hwnd) };
        let ppp = i32::try_from(ppp).ok().filter(|p| *p > 0).unwrap_or(96);
        points * ppp / 96
    }

    /// L'appli elle-même est-elle au premier plan ?
    fn l_appli_est_devant() -> bool {
        let mut processus = 0_u32;
        // SAFETY : lecture sans argument ; une fenêtre disparue entre-temps laisse zéro.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&raw mut processus)) };
        processus == std::process::id()
    }

    fn actualiser(hwnd: HWND) {
        let a_montrer = affichage()
            .as_ref()
            .map(|a| !(a.sauf_devant_l_appli && l_appli_est_devant()));
        if a_montrer != Some(true) {
            // SAFETY : fenêtre valide ; le retour dit seulement si elle était visible.
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            return;
        }
        let (largeur, hauteur) = (echelle(hwnd, LARGEUR), echelle(hwnd, HAUTEUR));
        // SAFETY : lecture sans argument.
        let ecran = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        // SAFETY : fenêtre valide ; replacée au-dessus sans prendre la main.
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                (ecran - largeur) / 2,
                0,
                largeur,
                hauteur,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        // SAFETY : fenêtre valide.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    fn ecrire(
        contexte: HDC,
        hwnd: HWND,
        texte: &str,
        zone: RECT,
        points: i32,
        gras: bool,
        couleur: COLORREF,
    ) {
        let mut zone = zone;
        let mut lettres: Vec<u16> = texte.encode_utf16().collect();
        // SAFETY : police créée ici, rendue après le dessin.
        let police = unsafe {
            CreateFontW(
                -echelle(hwnd, points),
                0,
                0,
                0,
                if gras { 700 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            )
        };
        // SAFETY : contexte du dessin en cours, objets créés ci-dessus.
        unsafe {
            let ancienne = SelectObject(contexte, police.into());
            SetTextColor(contexte, couleur);
            SetBkMode(contexte, TRANSPARENT);
            DrawTextW(
                contexte,
                &mut lettres,
                &raw mut zone,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(contexte, ancienne);
            let _ = DeleteObject(police.into());
        }
    }

    fn remplir(contexte: HDC, zone: RECT, couleur: COLORREF) {
        // SAFETY : pinceau créé ici, rendu après le remplissage.
        unsafe {
            let pinceau = CreateSolidBrush(couleur);
            FillRect(contexte, &raw const zone, pinceau);
            let _ = DeleteObject(pinceau.into());
        }
    }

    fn peindre(hwnd: HWND) {
        let lignes = affichage()
            .as_ref()
            .map(|a| (a.titre, seconde_ligne(&a.detail, a.fin, Instant::now())));
        let mut dessin = PAINTSTRUCT::default();
        // SAFETY : réponse à WM_PAINT, terminée par EndPaint.
        let contexte = unsafe { BeginPaint(hwnd, &raw mut dessin) };
        let mut zone = RECT::default();
        // SAFETY : fenêtre valide, structure locale.
        let _ = unsafe { GetClientRect(hwnd, &raw mut zone) };
        if let Some((titre, detail)) = lignes {
            remplir(contexte, zone, FOND);
            let trait_ = RECT {
                top: zone.bottom - echelle(hwnd, 3),
                ..zone
            };
            remplir(contexte, trait_, CYAN);
            let milieu = zone.bottom / 2;
            let haut = RECT {
                top: echelle(hwnd, 4),
                bottom: milieu + echelle(hwnd, 2),
                ..zone
            };
            let bas = RECT {
                top: milieu,
                bottom: zone.bottom - echelle(hwnd, 6),
                ..zone
            };
            ecrire(contexte, hwnd, titre, haut, 20, true, CYAN);
            ecrire(contexte, hwnd, &detail, bas, 15, false, TEXTE);
        }
        // SAFETY : fin du dessin commencé ci-dessus.
        let _ = unsafe { EndPaint(hwnd, &raw const dessin) };
    }

    unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match message {
            WM_TIMER => actualiser(hwnd),
            WM_PAINT => peindre(hwnd),
            // SAFETY : les autres messages vont au traitement de Windows, tels que reçus.
            _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
        }
        LRESULT(0)
    }

    /// Crée le bandeau et traite ses messages jusqu'à la fin de l'appli.
    pub(super) fn tenir() {
        let classe_nom: PCWSTR = w!("AriaCockpitBandeau");
        // SAFETY : le module de l'exe lui-même.
        let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
            return;
        };
        let classe = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: classe_nom,
            ..WNDCLASSW::default()
        };
        // SAFETY : structure locale complète, nom constant.
        if unsafe { RegisterClassW(&raw const classe) } == 0 {
            return;
        }
        // SAFETY : classe enregistrée ci-dessus ; fenêtre cachée jusqu'au premier tour de minuterie.
        let creation = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                classe_nom,
                w!("Assistant en cours"),
                WS_POPUP,
                0,
                0,
                LARGEUR,
                HAUTEUR,
                None,
                None,
                Some(module.into()),
                None,
            )
        };
        let Ok(hwnd) = creation else {
            return;
        };
        // SAFETY : fenêtre « layered » créée ci-dessus.
        let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 235, LWA_ALPHA) };
        // SAFETY : fenêtre valide, minuterie sans rappel : elle envoie WM_TIMER.
        unsafe { SetTimer(Some(hwnd), 1, 250, None) };
        let mut message = MSG::default();
        // SAFETY : boucle des messages de ce fil ; zéro ou -1 l'arrête.
        while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
            // SAFETY : message reçu ci-dessus.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_chrono_compte_en_minutes_et_secondes() {
        assert_eq!(
            (chrono(5), chrono(185), chrono(900)),
            ("0:05".to_owned(), "3:05".to_owned(), "15:00".to_owned())
        );
    }

    #[test]
    fn la_seconde_ligne_dit_le_temps_restant_et_comment_arreter() {
        let maintenant = Instant::now();
        let fin = Some(maintenant + Duration::from_millis(82_400));
        assert_eq!(
            seconde_ligne("PALIER 3", fin, maintenant),
            "PALIER 3  ·  1:23 restantes  ·  Échap arrête la mesure"
        );
        assert!(seconde_ligne("PALIER 3", Some(maintenant), maintenant).contains("fin dans un instant"));
        assert_eq!(seconde_ligne("Réponds", None, maintenant), "Réponds");
    }
}
