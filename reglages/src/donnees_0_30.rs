//! La 0.30 réservait son dossier de données aux administrateurs (propriétaire « Administrateurs », héritage coupé, la
//! personne en lecture seule) : elle tournait élevée et croyait ces fichiers. La 0.31, sans droits, ne peut rien y
//! écrire. Ici, un processus élevé rend l'écriture à la personne, et désactive les tâches de la 0.30 qui reliraient ce
//! dossier avec les droits. La 0.31 ne croit rien de ce qu'elle y lit avec les droits.

// Tout ce module parle aux droits de Windows : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le
// rend sûr.
#![allow(unsafe_code)]

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetSecurityInfo,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
    UNPROTECTED_DACL_SECURITY_INFORMATION, WinBuiltinAdministratorsSid,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
};
use windows::core::{HSTRING, PCWSTR};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

use crate::systeme::Issue;
use crate::windows_gpu::commande_de_la_tache;
use crate::windows_reel::executer;
use crate::windows_tache_0_30::est_de_la_0_30;

/// Les tâches de la 0.30 qui lancent son ancien exe avec les droits, et lisent son dossier de données.
const TACHES: [&str; 2] = [
    r"Aria Cockpit\Zone de notification",
    r"Aria Cockpit\Limite de charge",
];
/// La tâche du réglage GPU, désactivée seulement si elle lance un autre exe que celui-ci.
const TACHES_GPU: [&str; 2] = [r"Aria Cockpit\Profil GPU", r"Aria\Profil GPU"];

struct Poignee(HANDLE);

impl Drop for Poignee {
    fn drop(&mut self) {
        // SAFETY : poignée ouverte par `ouvrir`, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Descripteur(PSECURITY_DESCRIPTOR);

impl Drop for Descripteur {
    fn drop(&mut self) {
        // SAFETY : descripteur alloué par Windows, libéré une seule fois.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// Ouvre le dossier lui-même : un lien ou une jonction posé à sa place est ouvert comme tel, jamais suivi. Tout ce qui
/// suit porte sur cet objet, même si son nom change entre-temps.
fn ouvrir(dossier: &Path, acces: u32) -> Issue<Poignee> {
    let chemin = HSTRING::from(dossier.as_os_str());
    // SAFETY : `chemin` vit pendant l'appel.
    let poignee = unsafe {
        CreateFileW(
            PCWSTR(chemin.as_ptr()),
            acces,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }
    .map_err(|e| format!("Dossier de données inaccessible : {e}"))?;
    let poignee = Poignee(poignee);
    let mut infos = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY : poignée valide, structure de la bonne taille.
    unsafe { GetFileInformationByHandle(poignee.0, &raw mut infos) }.map_err(|e| e.to_string())?;
    if infos.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || infos.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0
    {
        return Err(
            "Le dossier de données est un lien, ou n'est pas un dossier : rien n'est changé.".to_owned(),
        );
    }
    Ok(poignee)
}

/// Le propriétaire est-il « Administrateurs », et l'héritage coupé ?
fn droits_de(poignee: &Poignee) -> Issue<(bool, bool)> {
    let mut proprietaire = PSID::default();
    let mut descripteur = PSECURITY_DESCRIPTOR::default();
    // SAFETY : la poignée est ouverte avec READ_CONTROL ; les sorties désignent le descripteur, libéré par
    // `Descripteur`.
    let code = unsafe {
        GetSecurityInfo(
            poignee.0,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&raw mut proprietaire),
            None,
            None,
            None,
            Some(&raw mut descripteur),
        )
    };
    code.ok()
        .map_err(|e| format!("Droits du dossier illisibles : {e}"))?;
    let descripteur = Descripteur(descripteur);
    let mut controle = 0_u16;
    let mut revision = 0_u32;
    // SAFETY : descripteur rendu par Windows.
    unsafe { GetSecurityDescriptorControl(descripteur.0, &raw mut controle, &raw mut revision) }
        .map_err(|e| e.to_string())?;
    // SAFETY : le propriétaire désigne l'intérieur du descripteur, encore vivant.
    let administrateurs = unsafe { IsWellKnownSid(proprietaire, WinBuiltinAdministratorsSid) }.as_bool();
    Ok((administrateurs, controle & SE_DACL_PROTECTED.0 != 0))
}

/// Le dossier de profil du compte `sid`, tel que Windows le note : un processus élevé sous un autre compte n'a pas le
/// sien dans son environnement.
///
/// # Errors
/// Un compte inattendu, ou sans profil sur ce PC.
pub fn profil_du_compte(sid: &str) -> Issue<PathBuf> {
    if !sid_de_compte(sid) {
        return Err("Compte inattendu : rien n'est changé.".to_owned());
    }
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(format!(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{sid}"
        ))
        .and_then(|c| c.get_value::<String, _>("ProfileImagePath"))
        .map(PathBuf::from)
        .map_err(|e| format!("Profil du compte introuvable : {e}"))
}

/// La signature du verrou de la 0.30. Un dossier que la personne aurait préparé elle-même ne la porte pas : sans les
/// droits, on ne se donne pas « Administrateurs » pour propriétaire.
fn est_le_verrou(administrateurs: bool, heritage_coupe: bool) -> bool {
    administrateurs && heritage_coupe
}

/// Le dossier est-il verrouillé par la 0.30 ? Lecture seule, sans droits.
#[must_use]
pub fn verrouille(dossier: &Path) -> bool {
    ouvrir(dossier, READ_CONTROL.0)
        .and_then(|p| droits_de(&p))
        .is_ok_and(|(admins, coupe)| est_le_verrou(admins, coupe))
}

/// Pose la liste des droits `sddl` sur le dossier ouvert, qui hérite de nouveau de son parent ; Windows la propage à
/// son contenu.
fn poser_les_droits(poignee: &Poignee, sddl: &str) -> Issue {
    let texte = HSTRING::from(sddl);
    let mut descripteur = PSECURITY_DESCRIPTOR::default();
    // SAFETY : `texte` vit pendant l'appel ; le descripteur est libéré par `Descripteur`.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(texte.as_ptr()),
            SDDL_REVISION_1,
            &raw mut descripteur,
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let descripteur = Descripteur(descripteur);
    let mut presente = windows::core::BOOL(0);
    let mut defaut = windows::core::BOOL(0);
    let mut liste: *mut ACL = std::ptr::null_mut();
    // SAFETY : descripteur valide ; la liste désigne son intérieur.
    unsafe { GetSecurityDescriptorDacl(descripteur.0, &raw mut presente, &raw mut liste, &raw mut defaut) }
        .map_err(|e| e.to_string())?;
    // Une liste absente donnerait tous les droits à tout le monde.
    if !presente.as_bool() || liste.is_null() {
        return Err("Liste des droits vide : rien n'est changé.".to_owned());
    }
    // SAFETY : la poignée est ouverte avec WRITE_DAC ; la liste vit pendant l'appel.
    let code = unsafe {
        SetSecurityInfo(
            poignee.0,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | UNPROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(liste),
            None,
        )
    };
    code.ok()
        .map_err(|e| format!("Droits du dossier non rendus : {e}"))
}

/// Un SID de compte, et rien d'autre : il entre dans la liste des droits.
fn sid_de_compte(sid: &str) -> bool {
    sid.starts_with("S-1-5-21-")
        && sid.len() <= 184
        && sid.bytes().skip(2).all(|c| c.is_ascii_digit() || c == b'-')
}

/// Rend au compte `sid` l'écriture sur le dossier verrouillé par la 0.30. Demande les droits administrateur.
///
/// # Errors
/// Le dossier n'est pas verrouillé par la 0.30, est un lien, ou Windows refuse.
pub fn rendre_a(dossier: &Path, sid: &str) -> Issue {
    if !sid_de_compte(sid) {
        return Err("Compte inattendu : rien n'est changé.".to_owned());
    }
    let poignee = ouvrir(dossier, READ_CONTROL.0 | WRITE_DAC.0)?;
    let (admins, coupe) = droits_de(&poignee)?;
    if !est_le_verrou(admins, coupe) {
        return Err("Ce dossier n'est pas verrouillé par la 0.30 : rien n'est changé.".to_owned());
    }
    poser_les_droits(&poignee, &droits_rendus(sid))
}

/// Le système, les administrateurs et la personne : tout, pour eux et leur contenu.
fn droits_rendus(sid: &str) -> String {
    format!("D:(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{sid})")
}

/// Désactive les tâches de la 0.30 qui reliraient le dossier avec les droits. La fenêtre pose ensuite la question du
/// démarrage avec Windows, et la page Réglage GPU propose de recréer sa tâche. Demande les droits administrateur.
///
/// # Errors
/// Le refus du planificateur.
pub fn desactiver_les_taches(exe: &Path) -> Issue {
    let existe = |tache: &str| executer("schtasks.exe", &["/Query", "/TN", tache]).is_ok();
    let desactiver = |tache: &str| executer("schtasks.exe", &["/Change", "/TN", tache, "/DISABLE"]);
    for tache in TACHES {
        // Seule une tâche qui lance la copie de la 0.30 est désactivée : une autre, du même nom, n'est pas à nous.
        if existe(tache) && est_de_la_0_30(tache) {
            desactiver(tache)?;
        }
    }
    let deja_la_notre =
        commande_de_la_tache().is_some_and(|c| c.eq_ignore_ascii_case(&exe.to_string_lossy()));
    for tache in TACHES_GPU {
        if existe(tache) && !(deja_la_notre && tache == TACHES_GPU[0]) {
            desactiver(tache)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
    use windows::core::PWSTR;

    use super::*;

    const SID: &str = "S-1-5-21-1-2-3-1001";

    fn droits_en_texte(chemin: &Path) -> String {
        let chemin = HSTRING::from(chemin.as_os_str());
        // SAFETY : poignée fermée par `Poignee`.
        let poignee = Poignee(
            unsafe {
                CreateFileW(
                    PCWSTR(chemin.as_ptr()),
                    READ_CONTROL.0,
                    FILE_SHARE_READ,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    None,
                )
            }
            .unwrap(),
        );
        let mut descripteur = PSECURITY_DESCRIPTOR::default();
        // SAFETY : sorties valides, libérées par `Descripteur`.
        unsafe {
            GetSecurityInfo(
                poignee.0,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                Some(&raw mut descripteur),
            )
        }
        .ok()
        .unwrap();
        let descripteur = Descripteur(descripteur);
        let mut texte = PWSTR::null();
        // SAFETY : descripteur valide ; la chaîne est rendue par Windows puis libérée.
        unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descripteur.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &raw mut texte,
                None,
            )
            .unwrap();
            let lu = texte.to_string().unwrap();
            let _ = LocalFree(Some(HLOCAL(texte.0.cast())));
            lu
        }
    }

    #[test]
    fn seul_le_verrou_de_la_0_30_est_reconnu() {
        assert!(est_le_verrou(true, true));
        assert!(!est_le_verrou(false, true), "un dossier préparé sans droits");
        assert!(!est_le_verrou(true, false), "un dossier ordinaire");
        let t = tempfile::tempdir().unwrap();
        assert!(!verrouille(t.path()));
        assert!(!verrouille(&t.path().join("absent")));
    }

    #[test]
    fn les_droits_rendus_gagnent_le_contenu_et_l_heritage_revient() {
        let t = tempfile::tempdir().unwrap();
        let dossier = t.path().join(".Aria-Cockpit");
        std::fs::create_dir_all(dossier.join("cache")).unwrap();
        let poignee = ouvrir(&dossier, READ_CONTROL.0 | WRITE_DAC.0).unwrap();
        poser_les_droits(&poignee, &droits_rendus(SID)).unwrap();
        let (_, coupe) = droits_de(&poignee).unwrap();
        assert!(!coupe);
        for chemin in [&dossier, &dossier.join("cache")] {
            let droits = droits_en_texte(chemin);
            assert!(droits.contains(&format!("FA;;;{SID})")), "{droits}");
        }
    }

    #[test]
    fn un_compte_douteux_ou_un_fichier_sont_refuses() {
        let t = tempfile::tempdir().unwrap();
        for sid in ["S-1-1-0", "S-1-5-32-544", "S-1-5-21-1)(A;;FA;;;WD", ""] {
            assert!(rendre_a(t.path(), sid).is_err(), "{sid}");
        }
        let fichier = t.path().join("f");
        std::fs::write(&fichier, "x").unwrap();
        assert!(rendre_a(&fichier, SID).is_err());
        assert!(rendre_a(t.path(), SID).is_err(), "pas verrouillé : rien à rendre");
    }
}
