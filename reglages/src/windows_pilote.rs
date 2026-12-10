//! Les écritures dans le pilote NVIDIA : profil global et couleurs d'un écran. La lecture est dans `aria_pc::nvapi`.

// Tout ce module appelle NVAPI : l'exception `unsafe` vaut pour lui entier, et chaque bloc dit ce qui le rend sûr.
#![allow(unsafe_code)]

use aria_pc::nvapi::{
    self, COULEUR_ECRIRE, COULEUR_POSSIBLE, DonneesCouleur, Nvapi, PLAGE_AUTO, PLAGE_COMPLETE, PLAGE_LIMITEE,
    POLITIQUE_MEILLEURE_QUALITE, POLITIQUE_UTILISATEUR, Poignee, ReglageNatif, Session,
};
use aria_pc::pilote::{Plage, Politique};

use crate::systeme::Issue;

/// « Valeur par défaut » des champs de couleur.
const PAR_DEFAUT: u8 = 0xFE;
const REGLAGE_INTROUVABLE: i32 = -160;

fn enregistrer(session: &Session) -> Issue {
    // SAFETY : NvAPI_DRS_SaveSettings(session).
    let enregistrer: unsafe extern "C" fn(Poignee) -> i32 =
        unsafe { session.nvapi().fonction(nvapi::ENREGISTRER) }?;
    // SAFETY : session ouverte et valide.
    let statut = unsafe { enregistrer(session.poignees().0) };
    session.nvapi().controler(statut, "enregistrement des réglages")
}

pub(crate) fn ecrire(identifiant: u32, valeur: u32) -> Issue {
    let session = Session::ouvrir()?;
    // SAFETY : NvAPI_DRS_SetSetting(session, profil, réglage).
    let poser: unsafe extern "C" fn(Poignee, Poignee, *mut ReglageNatif) -> i32 =
        unsafe { session.nvapi().fonction(nvapi::ECRIRE_REGLAGE) }?;
    let mut natif = ReglageNatif::entier(identifiant, valeur);
    let (poignee, profil) = session.poignees();
    // SAFETY : poignées valides, structure versionnée de la taille attendue.
    let statut = unsafe { poser(poignee, profil, &raw mut *natif) };
    session.nvapi().controler(statut, "écriture d'un réglage")?;
    enregistrer(&session)
}

/// Remet la valeur d'usine : le réglage disparaît du profil global.
pub(crate) fn retablir(identifiant: u32) -> Issue {
    let session = Session::ouvrir()?;
    // SAFETY : NvAPI_DRS_RestoreProfileDefaultSetting(session, profil, identifiant).
    let rendre: unsafe extern "C" fn(Poignee, Poignee, u32) -> i32 =
        unsafe { session.nvapi().fonction(nvapi::RETABLIR_REGLAGE) }?;
    let (poignee, profil) = session.poignees();
    // SAFETY : poignées valides.
    let statut = unsafe { rendre(poignee, profil, identifiant) };
    if statut != REGLAGE_INTROUVABLE {
        session.nvapi().controler(statut, "retour à la valeur d'usine")?;
    }
    enregistrer(&session)
}

fn couleurs(nvapi: &Nvapi, ecran: u32, mut donnees: DonneesCouleur, commande: u8) -> Issue {
    // SAFETY : NvAPI_Disp_ColorControl(identifiant, NV_COLOR_DATA_V5).
    let controle: unsafe extern "C" fn(u32, *mut DonneesCouleur) -> i32 =
        unsafe { nvapi.fonction(nvapi::COULEURS) }?;
    donnees.commande = commande;
    // SAFETY : structure versionnée de 24 octets, vivante pendant l'appel.
    let statut = unsafe { controle(ecran, &raw mut donnees) };
    nvapi.controler(statut, "réglage des couleurs")
}

pub(crate) fn regler_couleurs(sortie: &str, politique: Politique, plage: Plage) -> Issue {
    let nvapi = Nvapi::ouvrir()?;
    let ecran = nvapi.identifiant_d_ecran(sortie)?;
    if politique == Politique::Pilote {
        // Retour au réglage d'usine : le pilote choisit tout.
        let mut donnees = DonneesCouleur::nouvelles(COULEUR_ECRIRE);
        donnees.format = PAR_DEFAUT;
        donnees.colorimetrie = PAR_DEFAUT;
        donnees.plage = PLAGE_AUTO;
        donnees.politique = POLITIQUE_MEILLEURE_QUALITE;
        return couleurs(nvapi, ecran, donnees, COULEUR_ECRIRE);
    }
    // Réglage manuel : format, colorimétrie et profondeur actuels sont gardés, seule la plage change.
    let mut donnees = nvapi::lire_donnees_couleur(sortie)?;
    donnees.plage = match plage {
        Plage::Complete => PLAGE_COMPLETE,
        Plage::Limitee => PLAGE_LIMITEE,
        Plage::Auto => PLAGE_AUTO,
    };
    donnees.politique = POLITIQUE_UTILISATEUR;
    // Le pilote confirme d'abord que la combinaison est possible : sinon, rien n'est modifié.
    couleurs(nvapi, ecran, donnees, COULEUR_POSSIBLE)?;
    couleurs(nvapi, ecran, donnees, COULEUR_ECRIRE)
}
