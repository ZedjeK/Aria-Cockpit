//! La base de registre de la machine, en lecture seule.

use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

fn cle(chemin: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(chemin).ok()
}

pub(crate) fn existe(chemin: &str) -> bool {
    cle(chemin).is_some()
}

pub(crate) fn texte(chemin: &str, nom: &str) -> Option<String> {
    cle(chemin)?.get_value(nom).ok()
}

pub(crate) fn entier(chemin: &str, nom: &str) -> Option<u32> {
    cle(chemin)?.get_value(nom).ok()
}

/// La clé s'ouvre-t-elle ? Faux aussi quand Windows la refuse sans droits : ne rien en conclure.
pub(crate) fn lisible(chemin: &str) -> bool {
    cle(chemin).is_some()
}

pub(crate) fn textes(chemin: &str, nom: &str) -> Vec<String> {
    cle(chemin)
        .and_then(|c| c.get_value(nom).ok())
        .unwrap_or_default()
}

pub(crate) fn octets(chemin: &str, nom: &str) -> Vec<u8> {
    cle(chemin)
        .and_then(|c| c.get_raw_value(nom).ok())
        .map(|v| v.bytes.into_owned())
        .unwrap_or_default()
}

pub(crate) fn sous_cles(chemin: &str) -> Vec<String> {
    cle(chemin)
        .map(|c| c.enum_keys().filter_map(Result::ok).collect())
        .unwrap_or_default()
}
