//! WMI en lecture, avec des accès qui ne plantent pas sur une propriété absente.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use wmi::{Variant, WMIConnection};

pub(crate) const CIMV2: &str = r"ROOT\CIMV2";
pub(crate) const STOCKAGE: &str = r"ROOT\Microsoft\Windows\Storage";
pub(crate) const RESEAU: &str = r"ROOT\StandardCimv2";
pub(crate) const MATERIEL: &str = r"ROOT\WMI";

/// Une ligne de résultat.
pub(crate) struct Ligne(HashMap<String, Variant>);

fn en_entier(valeur: &Variant) -> Option<i64> {
    match valeur {
        Variant::I1(v) => Some((*v).into()),
        Variant::I2(v) => Some((*v).into()),
        Variant::I4(v) => Some((*v).into()),
        Variant::I8(v) => Some(*v),
        Variant::UI1(v) => Some((*v).into()),
        Variant::UI2(v) => Some((*v).into()),
        Variant::UI4(v) => Some((*v).into()),
        Variant::UI8(v) => i64::try_from(*v).ok(),
        // WMI donne les entiers de 64 bits en texte.
        Variant::String(v) => v.trim().parse().ok(),
        _ => None,
    }
}

impl Ligne {
    pub(crate) fn texte(&self, nom: &str) -> String {
        match self.0.get(nom) {
            Some(Variant::String(v)) => v.trim().to_owned(),
            Some(autre) => en_entier(autre).map(|v| v.to_string()).unwrap_or_default(),
            None => String::new(),
        }
    }

    pub(crate) fn entier(&self, nom: &str) -> Option<i64> {
        self.0.get(nom).and_then(en_entier)
    }

    /// Un entier positif ; zéro si absent.
    pub(crate) fn naturel(&self, nom: &str) -> u64 {
        self.entier(nom).and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
    }

    /// Un petit entier positif ; zéro si absent.
    pub(crate) fn petit(&self, nom: &str) -> u32 {
        u32::try_from(self.naturel(nom)).unwrap_or(u32::MAX)
    }

    pub(crate) fn vrai(&self, nom: &str) -> Option<bool> {
        match self.0.get(nom) {
            Some(Variant::Bool(v)) => Some(*v),
            _ => None,
        }
    }

    /// Un caractère (`char16` de WMI), qu'il arrive en texte ou en nombre ; seules les lettres comptent.
    pub(crate) fn lettre(&self, nom: &str) -> Option<char> {
        let lettre = match self.0.get(nom)? {
            Variant::String(v) => v.chars().next(),
            autre => en_entier(autre)
                .and_then(|v| u32::try_from(v).ok())
                .and_then(char::from_u32),
        };
        lettre.filter(char::is_ascii_alphabetic)
    }

    pub(crate) fn textes(&self, nom: &str) -> Vec<String> {
        match self.0.get(nom) {
            Some(Variant::Array(valeurs)) => valeurs
                .iter()
                .filter_map(|v| match v {
                    Variant::String(texte) => Some(texte.trim().to_owned()),
                    autre => en_entier(autre).map(|n| n.to_string()),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// La valeur seule, ou la première d'un tableau.
    pub(crate) fn premier_texte(&self, nom: &str) -> String {
        self.textes(nom)
            .into_iter()
            .next()
            .unwrap_or_else(|| self.texte(nom))
    }

    pub(crate) fn entiers(&self, nom: &str) -> Vec<i64> {
        match self.0.get(nom) {
            Some(Variant::Array(valeurs)) => valeurs.iter().filter_map(en_entier).collect(),
            _ => Vec::new(),
        }
    }
}

thread_local! {
    /// Une connexion par espace de noms : l'ouvrir coûte plus cher que la plupart des requêtes.
    static CONNEXIONS: RefCell<HashMap<String, Rc<WMIConnection>>> = RefCell::new(HashMap::new());
}

fn connexion(espace: &str) -> Result<Rc<WMIConnection>, String> {
    if let Some(ouverte) = CONNEXIONS.with_borrow(|c| c.get(espace).cloned()) {
        return Ok(ouverte);
    }
    let nouvelle = Rc::new(WMIConnection::with_namespace_path(espace).map_err(|e| e.to_string())?);
    CONNEXIONS.with_borrow_mut(|c| c.insert(espace.to_owned(), Rc::clone(&nouvelle)));
    Ok(nouvelle)
}

/// Interroge un espace de noms.
pub(crate) fn lire(espace: &str, requete: &str) -> Result<Vec<Ligne>, String> {
    let lignes: Vec<HashMap<String, Variant>> =
        connexion(espace)?.raw_query(requete).map_err(|e| e.to_string())?;
    Ok(lignes.into_iter().map(Ligne).collect())
}
