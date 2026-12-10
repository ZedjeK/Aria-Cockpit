//! Les réglages NVIDIA : le profil global du pilote et la plage dynamique de chaque écran. Une valeur se garde sous la
//! forme `user:0x…` (choisie) ou `default:0x…` (d'usine), comme depuis la 0.30 : restaurer une valeur d'usine retire le
//! réglage du profil, pas seulement le même chiffre.

use aria_pc::pilote::{MARGE_GSYNC, PiloteNvidia, Plage, Politique, drs, relie_a_nvidia, taille_du_cache};
use aria_pc::profil::Profil;

use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::systeme::{Issue, Systeme};

const CHOISIE: &str = "user:";
const D_USINE: &str = "default:";

/// (valeur choisie, chiffre) d'une valeur gardée ; `None` si elle est illisible.
fn lire_brut(brut: &str) -> Option<(bool, u32)> {
    let (choisie, reste) = if let Some(reste) = brut.strip_prefix(CHOISIE) {
        (true, reste)
    } else {
        (false, brut.strip_prefix(D_USINE)?)
    };
    let hexa = reste.strip_prefix("0x").unwrap_or(reste);
    let sain = !hexa.is_empty() && hexa.len() <= 8 && hexa.bytes().all(|c| c.is_ascii_hexdigit());
    sain.then(|| u32::from_str_radix(hexa, 16).ok())
        .flatten()
        .map(|v| (choisie, v))
}

fn brut(choisie: bool, valeur: u32) -> String {
    let prefixe = if choisie { CHOISIE } else { D_USINE };
    format!("{prefixe}0x{valeur:08X}")
}

type Description = fn(u32) -> String;

fn valeur(choisie: bool, chiffre: u32, decrire: Description) -> Valeur {
    let texte = decrire(chiffre);
    if choisie {
        Valeur::nouvelle(brut(true, chiffre), texte)
    } else {
        Valeur::nouvelle(brut(false, chiffre), format!("{texte} (par défaut)"))
    }
}

fn lire_du_pilote(systeme: &dyn Systeme, id: u32, usine: u32, decrire: Description) -> Issue<Valeur> {
    let lue = systeme.pilote_lire(id)?;
    Ok(match lue.valeur {
        Some(v) if lue.choisie => valeur(true, v, decrire),
        autre => valeur(false, autre.unwrap_or(usine), decrire),
    })
}

fn ecrire_au_pilote(systeme: &dyn Systeme, id: u32, usine: u32, texte: &str) -> Issue {
    let (choisie, voulu) = lire_brut(texte).ok_or_else(|| format!("Valeur inattendue : {texte}"))?;
    if !choisie {
        systeme.pilote_retablir(id)?;
        if systeme.pilote_lire(id)?.valeur.unwrap_or(usine) == voulu {
            return Ok(());
        }
    }
    systeme.pilote_ecrire(id, voulu)
}

/// L'écran principal, quand la carte NVIDIA le pilote.
#[derive(Clone)]
struct Principal {
    sortie: String,
    nom: String,
    frequence_max: u32,
}

/// Quand un réglage du profil a un sens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Condition {
    Toujours,
    /// Rallumer G-SYNC : l'écran principal doit le permettre, même coupé.
    EcranCompatible,
    /// Synchronisation et limite d'images : G-SYNC doit être actif.
    GsyncActif,
}

struct DuProfil {
    fiche: Fiche,
    id: u32,
    usine: u32,
    description: Description,
    voulu: u32,
    /// La cible est la valeur d'usine elle-même (réglage retiré du profil).
    voulu_d_usine: bool,
    motif: String,
    atteint: fn(u32, u32) -> bool,
    condition: Condition,
    principal: Option<Principal>,
    /// Pourquoi le profil global n'est pas accessible.
    inaccessible: Option<String>,
}

impl DuProfil {
    fn condition(&self, systeme: &dyn Systeme) -> Option<String> {
        if self.condition == Condition::Toujours {
            return None;
        }
        let Some(ecran) = &self.principal else {
            return Some("Écran principal non relié à la carte NVIDIA".to_owned());
        };
        let etat = systeme.vrr(&ecran.sortie);
        if self.condition == Condition::EcranCompatible {
            return match etat {
                None => Some("État G-SYNC illisible (pilote antérieur à la version 525 ?)".to_owned()),
                Some(e) if !e.possible => Some(format!(
                    "{} ne permet pas G-SYNC (écran ou branchement)",
                    ecran.nom
                )),
                Some(_) => None,
            };
        }
        match etat {
            None => Some(
                "État G-SYNC illisible (pilote antérieur à la version 525 ?) : laissé au choix du jeu"
                    .to_owned(),
            ),
            Some(e) if !e.allume() => Some(format!(
                "G-SYNC inactif sur {} : laissé au choix du jeu",
                ecran.nom
            )),
            Some(_) if ecran.frequence_max <= MARGE_GSYNC + 30 => {
                Some("Fréquence de l'écran illisible".to_owned())
            }
            Some(_) => None,
        }
    }
}

impl Reglage for DuProfil {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        self.inaccessible.clone().or_else(|| self.condition(systeme))
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        lire_du_pilote(systeme, self.id, self.usine, self.description)
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: valeur(!self.voulu_d_usine, self.voulu, self.description),
            motif: self.motif.clone(),
        })
    }

    fn decrire(&self, texte: &str) -> Option<String> {
        lire_brut(texte).map(|(choisie, v)| valeur(choisie, v, self.description).affiche)
    }

    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        match (lire_brut(actuelle), lire_brut(cible)) {
            (Some((_, a)), Some((_, c))) => (self.atteint)(a, c),
            _ => false,
        }
    }

    fn appliquer(&self, systeme: &dyn Systeme, texte: &str) -> Issue {
        ecrire_au_pilote(systeme, self.id, self.usine, texte)
    }
}

fn identique(actuelle: u32, cible: u32) -> bool {
    actuelle == cible
}

/// Vers « plein écran », seul « désactivé » se corrige : les deux modes actifs sont laissés tels quels.
fn g_sync_atteint(actuelle: u32, cible: u32) -> bool {
    if cible == drs::VRR_PLEIN_ECRAN {
        actuelle != drs::VRR_COUPE
    } else {
        actuelle == cible
    }
}

/// Vers « Normal », seules les « performances maximales » se corrigent.
fn alimentation_atteinte(actuelle: u32, cible: u32) -> bool {
    if cible == drs::ALIMENTATION_NORMALE {
        actuelle != drs::ALIMENTATION_MAXIMALE
    } else {
        actuelle == cible
    }
}

fn frequence_atteinte(actuelle: u32, cible: u32) -> bool {
    actuelle & 1 == cible & 1
}

fn decrire_g_sync(v: u32) -> String {
    match v {
        drs::VRR_COUPE => "Désactivé".to_owned(),
        drs::VRR_PLEIN_ECRAN => "Plein écran seulement".to_owned(),
        drs::VRR_FENETRE_AUSSI => "Plein écran et fenêtré".to_owned(),
        n => format!("Valeur {n}"),
    }
}

fn decrire_latence(v: u32) -> String {
    match v {
        0 => "Choix du jeu".to_owned(),
        1 => "Une image en attente".to_owned(),
        n => format!("{n} images en attente"),
    }
}

fn decrire_vsync(v: u32) -> String {
    match v {
        drs::VSYNC_CHOIX_DU_JEU => "Choix du jeu",
        drs::VSYNC_COUPEE => "Désactivée",
        drs::VSYNC_FORCEE => "Activée",
        drs::VSYNC_RAPIDE => "Rapide",
        drs::VSYNC_MOITIE => "Demi-fréquence",
        drs::VSYNC_TIERS => "Tiers de fréquence",
        drs::VSYNC_QUART => "Quart de fréquence",
        n => return format!("Valeur 0x{n:08X}"),
    }
    .to_owned()
}

fn decrire_limite(v: u32) -> String {
    if v == 0 {
        "Aucune limite".to_owned()
    } else {
        format!("{v} images/s")
    }
}

fn decrire_frequence(v: u32) -> String {
    if v & drs::FREQUENCE_LA_PLUS_ELEVEE != 0 {
        "La plus élevée disponible".to_owned()
    } else {
        "Choix de l'application".to_owned()
    }
}

fn decrire_alimentation(v: u32) -> String {
    match v {
        0 => "Adaptatif",
        drs::ALIMENTATION_MAXIMALE => "Performances maximales",
        2 => "Contrôlé par le pilote",
        3 => "Performances constantes",
        4 => "Puissance minimale",
        drs::ALIMENTATION_NORMALE => "Normal",
        n => return format!("Valeur {n}"),
    }
    .to_owned()
}

fn decrire_optimus(v: u32) -> String {
    if v & drs::OPTIMUS_AUTOMATIQUE != 0 {
        "Sélection automatique".to_owned()
    } else if v & 0x3 == drs::OPTIMUS_NVIDIA {
        "Processeur NVIDIA haute performance".to_owned()
    } else {
        "Graphique intégré".to_owned()
    }
}

/// « Processeur graphique préféré » des portables Optimus : deux réglages lus et écrits ensemble (`valeur1;valeur2`).
struct Optimus {
    fiche: Fiche,
    inaccessible: Option<String>,
}

const PARTIES: [u32; 2] = [drs::OPTIMUS_COMPATIBILITE, drs::OPTIMUS_RENDU];

fn parties(texte: &str) -> Option<[(&str, u32); 2]> {
    let (a, b) = texte.split_once(';')?;
    let mode = |t: &str| {
        let (_, v) = lire_brut(t)?;
        Some(if v & drs::OPTIMUS_AUTOMATIQUE != 0 {
            drs::OPTIMUS_AUTOMATIQUE
        } else {
            v & 0x3
        })
    };
    Some([(a, mode(a)?), (b, mode(b)?)])
}

impl Reglage for Optimus {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        self.inaccessible.clone()
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let [compat, rendu] =
            PARTIES.map(|id| lire_du_pilote(systeme, id, drs::OPTIMUS_AUTOMATIQUE, decrire_optimus));
        let (compat, rendu) = (compat?, rendu?);
        Ok(Valeur::nouvelle(
            format!("{};{}", compat.brut, rendu.brut),
            compat.affiche,
        ))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        let nvidia = valeur(true, drs::OPTIMUS_NVIDIA, decrire_optimus);
        Ok(Cible {
            valeur: Valeur::nouvelle(format!("{0};{0}", nvidia.brut), nvidia.affiche),
            motif:
                "Tous les logiciels utilisent la carte NVIDIA : plus de performances, mais nettement moins \
                    d'autonomie sur batterie. Effet au prochain lancement de chaque application."
                    .to_owned(),
        })
    }

    fn decrire(&self, texte: &str) -> Option<String> {
        let [(premiere, _), _] = parties(texte)?;
        lire_brut(premiere).map(|(choisie, v)| valeur(choisie, v, decrire_optimus).affiche)
    }

    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        match (parties(actuelle), parties(cible)) {
            (Some(a), Some(c)) => a.map(|p| p.1) == c.map(|p| p.1),
            _ => false,
        }
    }

    fn appliquer(&self, systeme: &dyn Systeme, texte: &str) -> Issue {
        let morceaux = parties(texte).ok_or_else(|| format!("Valeur inattendue : {texte}"))?;
        for (id, (morceau, _)) in PARTIES.into_iter().zip(morceaux) {
            ecrire_au_pilote(systeme, id, drs::OPTIMUS_AUTOMATIQUE, morceau)?;
        }
        Ok(())
    }
}

fn couleur(politique: Politique, plage: Plage) -> Valeur {
    let texte = match plage {
        Plage::Complete => "Complète (0-255)",
        Plage::Limitee => "Limitée (16-235)",
        Plage::Auto => "Automatique",
    };
    let (prefixe, suite) = match politique {
        Politique::Utilisateur => ("user", ""),
        Politique::Pilote => ("driver", " (par défaut)"),
    };
    let plage = match plage {
        Plage::Complete => "full",
        Plage::Limitee => "limited",
        Plage::Auto => "auto",
    };
    Valeur::nouvelle(format!("{prefixe}:{plage}"), format!("{texte}{suite}"))
}

fn lire_couleur(texte: &str) -> Option<(Politique, Plage)> {
    let (politique, plage) = texte.split_once(':')?;
    let politique = match politique {
        "user" => Politique::Utilisateur,
        "driver" => Politique::Pilote,
        _ => return None,
    };
    let plage = match plage {
        "full" => Plage::Complete,
        "limited" => Plage::Limitee,
        "auto" => Plage::Auto,
        _ => return None,
    };
    Some((politique, plage))
}

struct PlageDynamique {
    fiche: Fiche,
    sortie: String,
    inaccessible: Option<String>,
}

impl Reglage for PlageDynamique {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        self.inaccessible.clone()
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let c = systeme.couleurs(&self.sortie)?;
        Ok(couleur(c.politique, c.plage))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: couleur(Politique::Utilisateur, Plage::Complete),
            motif: "En plage limitée, les noirs paraissent gris et l'image voilée. Si l'écran a un réglage « niveau de \
                    noir HDMI » ou « plage RGB », mets-le sur Complet ou Élevé."
                .to_owned(),
        })
    }

    fn decrire(&self, texte: &str) -> Option<String> {
        lire_couleur(texte).map(|(politique, plage)| couleur(politique, plage).affiche)
    }

    /// Vers « Complète », seule la plage limitée se corrige. Rendre la main au pilote : c'est lui qui choisit alors la
    /// plage, seule la politique se vérifie.
    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        match (lire_couleur(actuelle), lire_couleur(cible)) {
            (Some((politique, _)), Some((Politique::Pilote, _))) => politique == Politique::Pilote,
            (Some((_, a)), Some((_, Plage::Complete))) => a != Plage::Limitee,
            (Some((_, a)), Some((_, c))) => a == c,
            _ => false,
        }
    }

    fn appliquer(&self, systeme: &dyn Systeme, texte: &str) -> Issue {
        let (politique, plage) = lire_couleur(texte).ok_or_else(|| format!("Valeur inattendue : {texte}"))?;
        systeme.regler_couleurs(&self.sortie, politique, plage)
    }
}

fn fiche(id: &str, nom: &str) -> Fiche {
    Fiche::nouvelle(id, nom, Categorie::Nvidia)
}

/// Les réglages NVIDIA, dans l'ordre de la page ; rien sans carte NVIDIA. G-SYNC d'abord : la synchronisation et la
/// limite d'images ne s'appliquent que s'il est actif.
pub(crate) fn reglages(profil: &Profil) -> Vec<Box<dyn Reglage>> {
    if profil.carte_nvidia().is_none() {
        return Vec::new();
    }
    let pilote = profil.pilote_nvidia.clone().unwrap_or_else(|| PiloteNvidia {
        erreur: Some("pilote non analysé".to_owned()),
        ..PiloteNvidia::default()
    });
    let sans_pilote = pilote
        .erreur
        .as_ref()
        .map(|e| format!("Pilote NVIDIA injoignable : {e}"));
    let sans_profil = sans_pilote.clone().or_else(|| {
        pilote
            .erreur_reglages
            .as_ref()
            .map(|e| format!("Réglages du pilote illisibles : {e}"))
    });
    let principal = profil.ecran_principal_nvidia().map(|e| Principal {
        sortie: e.sortie.clone(),
        nom: e.nom.clone(),
        frequence_max: e.frequence_max,
    });
    let hertz = principal.as_ref().map_or(0, |p| p.frequence_max);

    let du_profil = |fiche: Fiche, id, usine, description: Description, voulu, motif: &str| DuProfil {
        fiche,
        id,
        usine,
        description,
        voulu,
        voulu_d_usine: false,
        motif: motif.to_owned(),
        atteint: identique,
        condition: Condition::Toujours,
        principal: principal.clone(),
        inaccessible: sans_profil.clone(),
    };

    let mut g_sync = du_profil(
        fiche("nvidia.gsync", "G-SYNC"),
        drs::MODE_VRR,
        drs::VRR_PLEIN_ECRAN,
        decrire_g_sync,
        drs::VRR_PLEIN_ECRAN,
        "G-SYNC est coupé dans le pilote : l'écran garde une fréquence fixe, avec déchirures ou latence de la \
         synchronisation verticale. Le mode plein écran est celui du pilote par défaut. Relis ensuite la page : Aria \
         proposera la synchronisation et la limite d'images adaptées. Ferme l'application NVIDIA avant d'appliquer.",
    );
    // Couper G-SYNC est parfois voulu (fréquence fixe pour le jeu compétitif) : on ne le rallume qu'à la demande.
    g_sync.fiche.coche = false;
    g_sync.atteint = g_sync_atteint;
    g_sync.condition = Condition::EcranCompatible;

    let latence = du_profil(
        fiche("nvidia.lowlatency", "Mode faible latence"),
        drs::FAIBLE_LATENCE,
        0,
        decrire_latence,
        1,
        "Une seule image en attente au lieu de 1 à 3 : moins de latence dans les jeux DirectX 9 et 11. Les jeux avec \
         NVIDIA Reflex utilisent leur propre réglage, plus efficace. L'application NVIDIA peut continuer d'afficher \
         « Désactivé » pour son mode de faible latence : Aria règle le nombre d'images en attente, pas cet \
         interrupteur.",
    );
    let mut vsync = du_profil(
        fiche("nvidia.vsync", "Synchronisation verticale (pilote)"),
        drs::VSYNC,
        drs::VSYNC_CHOIX_DU_JEU,
        decrire_vsync,
        drs::VSYNC_FORCEE,
        "Avec G-SYNC, la synchronisation du pilote supprime les dernières déchirures ; la limite d'images par seconde \
         évite sa latence. Désactive la synchronisation verticale dans les jeux.",
    );
    vsync.condition = Condition::GsyncActif;
    let mut limite = du_profil(
        fiche("nvidia.framelimit", "Nombre d'images par seconde maximal"),
        drs::LIMITE_D_IMAGES,
        0,
        decrire_limite,
        hertz.saturating_sub(MARGE_GSYNC),
        &format!(
            "Écran G-SYNC à {hertz} Hz : rester {MARGE_GSYNC} images/s sous la fréquence maximale garde G-SYNC actif, \
             sans la latence de la synchronisation verticale. Les jeux avec NVIDIA Reflex se limitent d'eux-mêmes."
        ),
    );
    limite.condition = Condition::GsyncActif;
    let mut frequence = du_profil(
        fiche("nvidia.preferredrefresh", "Fréquence préférée"),
        drs::FREQUENCE_PREFEREE,
        0,
        decrire_frequence,
        drs::FREQUENCE_LA_PLUS_ELEVEE,
        "Les jeux en plein écran exclusif démarrent à la fréquence maximale de l'écran au lieu de 60 Hz.",
    );
    frequence.atteint = frequence_atteinte;
    let cache = du_profil(
        fiche("nvidia.shadercache", "Taille du cache des shaders"),
        drs::CACHE_DES_SHADERS,
        drs::CACHE_PAR_DEFAUT,
        taille_du_cache,
        drs::CACHE_ILLIMITE,
        "Un cache plein oblige à recompiler les shaders, d'où des saccades en jeu. Il ne grossit qu'au besoin, dans \
         le dossier DXCache du disque système.",
    );
    let mut alimentation = du_profil(
        fiche("nvidia.power", "Gestion de l'alimentation (carte graphique)"),
        drs::ALIMENTATION,
        drs::ALIMENTATION_NORMALE,
        decrire_alimentation,
        drs::ALIMENTATION_NORMALE,
        "« Performances maximales » garde la carte à haute fréquence dès qu'une application 3D est ouverte : plus \
         chaude et plus bruyante, sans gain mesuré en jeu.",
    );
    alimentation.voulu_d_usine = true;
    alimentation.atteint = alimentation_atteinte;

    let mut tous: Vec<Box<dyn Reglage>> = [g_sync, latence, vsync, limite, frequence, cache, alimentation]
        .into_iter()
        .map(|r| Box::new(r) as Box<dyn Reglage>)
        .collect();
    if profil.optimus() {
        let mut fiche = fiche("nvidia.optimus", "Processeur graphique préféré");
        fiche.coche = false;
        tous.push(Box::new(Optimus {
            fiche,
            inaccessible: sans_profil.clone(),
        }));
    }
    for ecran in profil.ecrans.iter().filter(|e| relie_a_nvidia(e)) {
        let couleurs = pilote.ecran(&ecran.sortie).and_then(|e| e.couleurs);
        let inaccessible = sans_pilote.clone().or_else(|| match couleurs {
            _ if ecran.hdr_actif == Some(true) => Some("HDR actif : couleurs gérées par Windows".to_owned()),
            None => Some("Couleurs de l'écran illisibles via NVAPI".to_owned()),
            Some(c) if !c.rgb => Some("Sortie en YCbCr : plage gérée par l'écran".to_owned()),
            Some(_) => None,
        });
        tous.push(Box::new(PlageDynamique {
            fiche: fiche(
                &format!("nvidia.range.{}", ecran.sortie),
                &format!("Plage dynamique : {}", ecran.nom),
            ),
            sortie: ecran.sortie.clone(),
            inaccessible,
        }));
    }
    tous
}

#[cfg(test)]
mod tests {
    use aria_pc::pilote::{Couleurs, EcranNvidia, EtatVrr};
    use aria_pc::profil::{CarteGraphique, Constructeur, Ecran};

    use super::*;
    use crate::faux::Faux;
    use crate::moteur::ligne;

    const SORTIE: &str = r"\\.\DISPLAY1";
    const POSSIBLE: EtatVrr = EtatVrr {
        actif: false,
        possible: true,
        demande: false,
        en_cours: false,
    };

    fn pc(nvidia: bool) -> Profil {
        Profil {
            cartes: vec![CarteGraphique {
                nom: "NVIDIA GeForce RTX 4080 SUPER".to_owned(),
                constructeur: Constructeur::Nvidia,
                ..CarteGraphique::default()
            }],
            ecrans: vec![Ecran {
                sortie: SORTIE.to_owned(),
                nom: "LG UltraGear".to_owned(),
                carte: if nvidia {
                    "NVIDIA GeForce RTX 4080 SUPER"
                } else {
                    "Intel UHD Graphics"
                }
                .to_owned(),
                principal: true,
                frequence_max: 144,
                ..Ecran::default()
            }],
            pilote_nvidia: Some(PiloteNvidia {
                ecrans: vec![EcranNvidia {
                    sortie: SORTIE.to_owned(),
                    vrr: Some(POSSIBLE),
                    couleurs: Some(Couleurs {
                        politique: Politique::Pilote,
                        plage: Plage::Limitee,
                        rgb: true,
                    }),
                }],
                ..PiloteNvidia::default()
            }),
            ..Profil::default()
        }
    }

    fn trouver<'a>(reglages: &'a [Box<dyn Reglage>], id: &str) -> &'a dyn Reglage {
        reglages.iter().find(|r| r.fiche().id == id).unwrap().as_ref()
    }

    fn avec_vrr(etat: EtatVrr) -> Faux {
        let faux = Faux::default();
        faux.etat().vrr = Some(etat);
        faux
    }

    #[test]
    fn rien_sans_carte_nvidia_et_g_sync_en_tete_sinon() {
        assert!(reglages(&Profil::default()).is_empty());
        let tous = reglages(&pc(true));
        assert_eq!(tous[0].fiche().id, "nvidia.gsync");
        assert!(!tous[0].fiche().coche);
        assert_eq!(tous[1].fiche().id, "nvidia.lowlatency");
        assert_eq!(tous.last().unwrap().fiche().id, format!("nvidia.range.{SORTIE}"));
    }

    #[test]
    fn g_sync_coupe_se_rallume_et_un_mode_actif_est_laisse() {
        let faux = avec_vrr(POSSIBLE);
        let tous = reglages(&pc(true));
        let g_sync = trouver(&tous, "nvidia.gsync");
        assert!(!ligne(g_sync, &faux).a_changer(), "valeur d'usine : déjà actif");
        for mode in [1, 2] {
            faux.etat().pilote.insert(drs::MODE_VRR, mode);
            assert!(!ligne(g_sync, &faux).a_changer());
        }
        faux.etat().pilote.insert(drs::MODE_VRR, 0);
        let vue = ligne(g_sync, &faux);
        assert!(vue.a_changer());
        let avant = vue.actuelle.unwrap();
        assert_eq!(
            (avant.brut.as_str(), avant.affiche.as_str()),
            ("user:0x00000000", "Désactivé")
        );
        g_sync.appliquer(&faux, &vue.cible.unwrap().valeur.brut).unwrap();
        assert_eq!(faux.etat().pilote.get(&drs::MODE_VRR), Some(&1));
        // La restauration remet bien 0, et pas « n'importe quoi sauf 0 ».
        assert!(!g_sync.atteint("user:0x00000001", &avant.brut));
        g_sync.appliquer(&faux, &avant.brut).unwrap();
        assert_eq!(faux.etat().pilote.get(&drs::MODE_VRR), Some(&0));
    }

    #[test]
    fn remettre_une_valeur_d_usine_retire_le_reglage_du_profil() {
        let faux = avec_vrr(POSSIBLE);
        faux.etat().pilote.insert(drs::MODE_VRR, 2);
        let tous = reglages(&pc(true));
        trouver(&tous, "nvidia.gsync")
            .appliquer(&faux, "default:0x00000001")
            .unwrap();
        assert!(!faux.etat().pilote.contains_key(&drs::MODE_VRR));
    }

    #[test]
    fn la_limite_d_images_demande_g_sync_actif_et_vise_sous_la_frequence() {
        let tous = reglages(&pc(true));
        let limite = trouver(&tous, "nvidia.framelimit");
        let coupe = avec_vrr(POSSIBLE);
        assert!(
            ligne(limite, &coupe)
                .sans_objet
                .is_some_and(|s| s.contains("inactif"))
        );
        let actif = avec_vrr(EtatVrr {
            demande: true,
            ..POSSIBLE
        });
        let vue = ligne(limite, &actif);
        assert_eq!(vue.cible.unwrap().valeur.affiche, "141 images/s");
        assert_eq!(vue.actuelle.unwrap().affiche, "Aucune limite (par défaut)");
    }

    #[test]
    fn sans_ecran_nvidia_ni_g_sync_ni_plage() {
        let tous = reglages(&pc(false));
        let vue = ligne(trouver(&tous, "nvidia.gsync"), &avec_vrr(POSSIBLE));
        assert_eq!(
            vue.sans_objet.as_deref(),
            Some("Écran principal non relié à la carte NVIDIA")
        );
        assert!(!tous.iter().any(|r| r.fiche().id.starts_with("nvidia.range.")));
    }

    #[test]
    fn une_plage_limitee_passe_en_complete_et_se_restaure() {
        let faux = Faux::default();
        faux.etat().couleurs = Some(Couleurs {
            politique: Politique::Pilote,
            plage: Plage::Limitee,
            rgb: true,
        });
        let tous = reglages(&pc(true));
        let plage = trouver(&tous, &format!("nvidia.range.{SORTIE}"));
        let vue = ligne(plage, &faux);
        assert!(vue.a_changer());
        plage.appliquer(&faux, "user:full").unwrap();
        assert!(!ligne(plage, &faux).a_changer());
        let avant = vue.actuelle.unwrap().brut;
        assert!(!plage.atteint("user:full", &avant));
        plage.appliquer(&faux, &avant).unwrap();
        assert_eq!(faux.etat().couleurs.map(|c| c.politique), Some(Politique::Pilote));
        // Le pilote choisit la plage qu'il veut : la restauration n'est pas un échec pour autant.
        assert!(plage.atteint("driver:auto", &avant));
    }

    #[test]
    fn une_valeur_trafiquee_est_refusee() {
        let tous = reglages(&pc(true));
        let faux = Faux::default();
        for texte in [
            "",
            "0x1",
            "user:",
            "user:0x1ffffffff",
            "user:0x1;rm",
            "autre:0x1",
            "user:+1",
        ] {
            assert_eq!(trouver(&tous, "nvidia.power").decrire(texte), None, "{texte}");
            assert!(trouver(&tous, "nvidia.power").appliquer(&faux, texte).is_err());
        }
        assert!(faux.etat().pilote.is_empty());
    }
}
