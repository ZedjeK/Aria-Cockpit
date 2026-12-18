//! Les mises à jour d'applications par winget, le gestionnaire de paquets officiel de Windows. winget n'offre pas de
//! sortie structurée pour `upgrade` : le tableau texte se lit grâce à son en-tête (quelle que soit la langue), en
//! tenant compte des caractères qui occupent deux colonnes (chinois, japonais…). Une ligne douteuse n'est jamais
//! proposée. L'appli tourne en administrateur : winget est cherché là où l'installe le paquet de Windows (`Program
//! Files\WindowsApps`, que seuls les administrateurs modifient), jamais par le chemin de l'utilisateur, et l'identifiant
//! d'un paquet vient de winget à une nouvelle recherche, jamais de l'interface.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::systeme::Issue;

/// La famille du paquet « Programme d'installation d'application » (App Installer), qui contient winget.
const FAMILLE: &str = "Microsoft.DesktopAppInstaller_8wekyb3d8bbwe";
/// Paquets que l'appli ne propose pas, avec la raison.
const EXCLUS: [(&str, &str); 1] = [(
    "Microsoft.AppInstaller",
    "Contient winget lui-même : il se met à jour par le Microsoft Store.",
)];
const DELAI_DE_LA_RECHERCHE: Duration = Duration::from_secs(180);
const DELAI_DES_NOTES: Duration = Duration::from_secs(45);
const DELAI_DE_L_INSTALLATION: Duration = Duration::from_secs(20 * 60);
/// Lignes et caractères gardés des notes de version : un aperçu.
const NOTES_LIGNES_MAX: usize = 8;
const NOTES_CARACTERES_MAX: usize = 600;

// ─── La lecture du tableau ───────────────────────────────────────────────────────────────────────────────────────

/// Une ligne du tableau de `winget upgrade`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    pub nom: String,
    pub id: String,
    pub version: String,
    pub disponible: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tableau {
    pub lignes: Vec<Ligne>,
    /// Les lignes que le tableau a données mais qu'on n'a pas su lire.
    pub illisibles: Vec<String>,
}

/// Retire les séquences de contrôle du terminal (couleurs, effacement de ligne) si winget en émet.
fn sans_controle(texte: &str) -> String {
    if !texte.contains('\u{1b}') {
        return texte.to_owned();
    }
    let mut sortie = String::with_capacity(texte.len());
    let mut caracteres = texte.chars().peekable();
    while let Some(c) = caracteres.next() {
        if c != '\u{1b}' {
            sortie.push(c);
            continue;
        }
        match caracteres.peek() {
            Some('[') => {
                caracteres.next();
                // Jusqu'à l'octet final d'une séquence CSI (de `@` à `~`).
                for suivant in caracteres.by_ref() {
                    if ('@'..='~').contains(&suivant) {
                        break;
                    }
                }
            }
            Some(']') => {
                caracteres.next();
                for suivant in caracteres.by_ref() {
                    if suivant == '\u{7}' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    sortie
}

/// winget réécrit sa ligne (animation, progression) avec « \r » : on garde le dernier état.
fn nettoyer(ligne: &str) -> String {
    let derniere = ligne.rsplit('\r').next().unwrap_or(ligne);
    sans_controle(derniere).trim_end().to_owned()
}

/// Largeur à l'écran : 2 pour les caractères « larges » (Asie de l'Est, émojis), 1 sinon.
fn largeur(c: char) -> usize {
    let v = u32::from(c);
    let large = matches!(
        v,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    );
    if large { 2 } else { 1 }
}

/// La colonne d'écran où commence chaque mot de l'en-tête.
fn debuts_de_colonnes(en_tete: &str) -> Vec<usize> {
    let mut debuts = Vec::new();
    let mut colonne = 0;
    let mut espace_avant = true;
    for c in en_tete.chars() {
        let espace = c == ' ';
        if !espace && espace_avant {
            debuts.push(colonne);
        }
        espace_avant = espace;
        colonne += largeur(c);
    }
    debuts
}

/// Découpe une ligne selon les colonnes d'écran de l'en-tête.
fn decouper(ligne: &str, debuts: &[usize]) -> Vec<String> {
    let mut cellules = vec![String::new(); debuts.len()];
    let mut colonne = 0;
    for c in ligne.chars() {
        let mut rang = 0;
        while rang + 1 < debuts.len() && debuts.get(rang + 1).is_some_and(|d| colonne >= *d) {
            rang += 1;
        }
        if let Some(cellule) = cellules.get_mut(rang) {
            cellule.push(c);
        }
        colonne += largeur(c);
    }
    cellules.iter().map(|c| c.trim().to_owned()).collect()
}

fn ligne_valide(l: &Ligne) -> bool {
    let sans_espace = |t: &str| !t.chars().any(char::is_whitespace);
    !l.nom.is_empty()
        && !l.id.is_empty()
        && sans_espace(&l.id)
        && !l.version.is_empty()
        && !l.disponible.is_empty()
        && l.disponible.chars().any(|c| c.is_ascii_digit())
        && sans_espace(&l.disponible)
        && l.source.as_deref().is_none_or(sans_espace)
}

/// Lit le tableau de `winget upgrade` ; `None` si la sortie n'en contient pas.
#[must_use]
pub fn lire_le_tableau(sortie: &str) -> Option<Tableau> {
    let lignes: Vec<String> = sortie.replace("\r\n", "\n").split('\n').map(nettoyer).collect();
    let separateur = lignes
        .iter()
        .position(|l| l.chars().count() >= 10 && l.chars().all(|c| c == '-'))?;
    if separateur < 1 {
        return None;
    }
    let debuts = debuts_de_colonnes(lignes.get(separateur - 1)?);
    if !(4..=5).contains(&debuts.len()) {
        return None;
    }
    let mut tableau = Tableau {
        lignes: Vec::new(),
        illisibles: Vec::new(),
    };
    for ligne in lignes.iter().skip(separateur + 1) {
        if ligne.trim().is_empty() {
            // Fin du premier tableau.
            break;
        }
        let cellules = decouper(ligne, &debuts);
        let cellule = |i: usize| cellules.get(i).cloned().unwrap_or_default();
        // Une ligne de bilan (« 3 mises à niveau disponibles. ») est trop courte pour atteindre la colonne de l'id.
        if cellule(1).is_empty() {
            break;
        }
        let candidate = Ligne {
            nom: cellule(0),
            id: cellule(1),
            version: cellule(2),
            disponible: cellule(3),
            source: Some(cellule(4)).filter(|s| debuts.len() > 4 && !s.is_empty()),
        };
        if ligne_valide(&candidate) {
            tableau.lignes.push(candidate);
        } else {
            tableau.illisibles.push(if candidate.nom.is_empty() {
                ligne.trim().to_owned()
            } else {
                candidate.nom
            });
        }
    }
    Some(tableau)
}

/// La dernière ligne utile de la sortie (souvent le message d'erreur de winget).
#[must_use]
pub fn dernier_message(sortie: &str) -> String {
    sortie
        .replace("\r\n", "\n")
        .split('\n')
        .map(nettoyer)
        .rfind(|l| l.trim().chars().count() > 2 && !l.trim().chars().all(|c| "-\\|/█▒ ".contains(c)))
        .map_or_else(|| "aucun détail".to_owned(), |l| l.trim().to_owned())
}

// ─── Le code de sortie ───────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Statut {
    Installee,
    /// Déjà à jour, ou une version plus récente est là.
    DejaAJour,
    Echec,
    Annulee,
}

/// Traduit le code de sortie de `winget upgrade` (codes officiels `APPINSTALLER_CLI_ERROR_*`).
#[must_use]
pub fn interpreter_le_code(code: i32, sortie: &str) -> (Statut, bool, Option<String>) {
    let message = |t: &str| Some(t.to_owned());
    // Le code est un HRESULT signé : sa valeur binaire est celle des codes officiels.
    match u32::from_ne_bytes(code.to_ne_bytes()) {
        0 => (Statut::Installee, false, None),
        0x8A15_0109 | 0x8A15_010B => (Statut::Installee, true, None),
        0x8A15_002B => (
            Statut::DejaAJour,
            false,
            message("Aucune mise à jour applicable : l'application s'est peut-être déjà mise à jour."),
        ),
        0x8A15_010D => (
            Statut::DejaAJour,
            false,
            message("Cette version est déjà installée."),
        ),
        0x8A15_010E => (
            Statut::DejaAJour,
            false,
            message("Une version plus récente est déjà installée."),
        ),
        0x8A15_0101 | 0x8A15_0103 | 0x8A15_0111 => (
            Statut::Echec,
            false,
            message("Application en cours d'utilisation : ferme-la puis réessaie."),
        ),
        0x8A15_0102 => (
            Statut::Echec,
            false,
            message("Une autre installation est en cours : réessaie dans quelques minutes."),
        ),
        0x8A15_0104 | 0x8A15_0110 => (
            Statut::Echec,
            false,
            message("Dépendance manquante ou impossible à installer."),
        ),
        0x8A15_0105 => (Statut::Echec, false, message("Espace disque insuffisant.")),
        0x8A15_0106 => (
            Statut::Echec,
            false,
            message("Mémoire insuffisante : ferme d'autres applications."),
        ),
        0x8A15_0107 => (Statut::Echec, false, message("Connexion internet nécessaire.")),
        0x8A15_010A => (
            Statut::Echec,
            false,
            message("Un redémarrage est nécessaire avant cette installation."),
        ),
        0x8A15_010C => (Statut::Echec, false, message("Installation annulée.")),
        0x8A15_010F | 0x8A15_003A | 0x8A15_001B | 0x8A15_001C => (
            Statut::Echec,
            false,
            message("Bloqué par une stratégie de l'organisation."),
        ),
        0x8A15_0113 => (
            Statut::Echec,
            false,
            message("Ce paquet n'est pas compatible avec ce système."),
        ),
        0x8A15_0114 => (
            Statut::Echec,
            false,
            message(
                "Ce programme ne permet pas la mise à jour automatique : passe par l'application elle-même.",
            ),
        ),
        0x8A15_008E => (
            Statut::Echec,
            false,
            message(
                "La nouvelle version utilise un autre type d'installateur : winget ne peut pas faire la mise à jour. \
                 Utilise la mise à jour intégrée à l'application, ou désinstalle-la puis installe la nouvelle version \
                 depuis le site de l'éditeur.",
            ),
        ),
        autre => (
            Statut::Echec,
            false,
            Some(format!(
                "winget a échoué (code 0x{autre:08X}) : {}",
                dernier_message(sortie)
            )),
        ),
    }
}

// ─── L'avancement d'une installation ─────────────────────────────────────────────────────────────────────────────

/// Ce que winget écrit pendant une installation : la barre de téléchargement (« ███▒▒▒  45.2 MB / 98.1 MB »), le
/// pourcentage (« ███▒▒▒  60% »), puis le lancement de l'installateur. Une instance par installation.
#[derive(Debug, Default)]
pub struct Avancement {
    telechargement_vu: bool,
    telechargement_fini: bool,
    installation_annoncee: bool,
}

fn en_octets(nombre: &str, unite: &str) -> f64 {
    let valeur: f64 = nombre.replace(',', ".").parse().unwrap_or(0.0);
    match unite.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some('K') => valeur * 1024.0,
        Some('M') => valeur * 1024.0 * 1024.0,
        Some('G') => valeur * 1024.0 * 1024.0 * 1024.0,
        _ => valeur,
    }
}

fn taille(octets: f64) -> String {
    const KO: f64 = 1024.0;
    if octets >= KO * KO * KO {
        format!("{:.1} Go", octets / KO / KO / KO).replace('.', ",")
    } else if octets >= KO * KO {
        format!("{:.0} Mo", octets / KO / KO)
    } else {
        format!("{:.0} Ko", octets / KO)
    }
}

/// « 45.2 MB / 98.1 MB » : (fait, total) en octets.
fn lire_les_octets(texte: &str) -> Option<(f64, f64)> {
    let mots: Vec<&str> = texte.split_whitespace().collect();
    let unite = |u: &str| {
        matches!(
            u.to_ascii_uppercase().as_str(),
            "B" | "KB" | "MB" | "GB" | "KIB" | "MIB" | "GIB"
        )
    };
    let nombre = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    // Cherche « <nombre> <unité> / <nombre> <unité> ».
    mots.windows(5).find_map(|m| match m {
        [a, ua, "/", b, ub] if nombre(a) && nombre(b) && unite(ua) && unite(ub) => {
            Some((en_octets(a, ua), en_octets(b, ub)))
        }
        _ => None,
    })
}

/// « 60% » : le pourcentage, de 0 à 100.
fn lire_le_pourcentage(texte: &str) -> Option<f64> {
    let fin = texte.find('%')?;
    let avant = texte.get(..fin)?.trim_end();
    let debut = avant.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |p| p + 1);
    let valeur: f64 = avant.get(debut..)?.parse().ok()?;
    (valeur <= 100.0).then_some(valeur)
}

impl Avancement {
    /// Un morceau écrit par winget, découpé sur « \r » et « \n » : le texte à montrer et l'avancement (0 à 1).
    pub fn lire(&mut self, morceau: &str) -> Option<(String, Option<f64>)> {
        let s = sans_controle(morceau);
        let s = s.trim();
        // Une animation d'attente (- \ | /).
        if s.chars().count() <= 1 {
            return None;
        }
        if let Some((fait, total)) = lire_les_octets(s)
            && total > 0.0
        {
            let fraction = (fait / total).clamp(0.0, 1.0);
            self.telechargement_vu = true;
            if fraction >= 0.999 {
                self.telechargement_fini = true;
            }
            return Some((
                format!(
                    "Téléchargement · {:.0} % · {} / {}",
                    fraction * 100.0,
                    taille(fait),
                    taille(total)
                ),
                Some(fraction),
            ));
        }
        let barre = s.contains('█') || s.contains('▒');
        if barre && let Some(pourcent) = lire_le_pourcentage(s) {
            let fraction = (pourcent / 100.0).clamp(0.0, 1.0);
            if !self.telechargement_fini && fraction >= 0.999 {
                self.telechargement_fini = true;
            }
            let phase = if self.telechargement_fini && self.telechargement_vu {
                "Installation"
            } else {
                "Progression"
            };
            return Some((format!("{phase} · {:.0} %", fraction * 100.0), Some(fraction)));
        }
        // Une ligne de texte après le téléchargement : l'installateur démarre.
        if self.telechargement_fini && !self.installation_annoncee && !barre {
            self.installation_annoncee = true;
            return Some(("Installation en cours…".to_owned(), None));
        }
        None
    }
}

// ─── Les notes de version ────────────────────────────────────────────────────────────────────────────────────────

/// Les notes de version d'un paquet, lues dans `winget show`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    pub adresse: Option<String>,
    pub texte: Option<String>,
}

/// Les notes dans la sortie de `winget show` : l'adresse (« Release Notes Url » ou « URL des notes de publication ») et
/// le texte (« Release Notes » ou « Notes de publication », lignes en retrait qui suivent). winget traduit ses
/// libellés selon la langue de Windows : l'anglais et le français sont reconnus.
#[must_use]
pub fn lire_les_notes(sortie: &str) -> Notes {
    let lignes: Vec<String> = sortie.replace("\r\n", "\n").split('\n').map(nettoyer).collect();
    let mut adresse = None;
    let mut texte: Vec<String> = Vec::new();
    for (i, ligne) in lignes.iter().enumerate() {
        if ligne.is_empty() || ligne.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((libelle, valeur)) = ligne.split_once(':') else {
            continue;
        };
        let libelle = libelle.trim().to_lowercase();
        let valeur = valeur.trim();
        if libelle == "release notes url" || libelle == "url des notes de publication" {
            adresse = adresse_web(valeur);
        } else if libelle == "release notes" || libelle == "notes de publication" {
            if !valeur.is_empty() {
                texte.push(valeur.to_owned());
            }
            // Les lignes en retrait qui suivent ; une ligne vide ne coupe le bloc que si la suite n'est plus en retrait.
            for (j, suivante) in lignes.iter().enumerate().skip(i + 1) {
                if suivante.trim().is_empty() {
                    let apres = lignes.iter().skip(j + 1).find(|l| !l.trim().is_empty());
                    if apres.is_some_and(|l| l.starts_with(char::is_whitespace)) {
                        continue;
                    }
                    break;
                }
                if !suivante.starts_with(char::is_whitespace) {
                    break;
                }
                texte.push(suivante.trim().to_owned());
            }
        }
    }
    Notes {
        adresse,
        texte: abreger(&texte),
    }
}

/// Une adresse absolue en HTTPS ou HTTP, sans espace ni caractère de contrôle.
fn adresse_web(texte: &str) -> Option<String> {
    let t = texte.trim();
    let bas = t.to_lowercase();
    ((bas.starts_with("https://") || bas.starts_with("http://"))
        && !t.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then(|| t.to_owned())
}

/// Un aperçu : quelques lignes, quelques centaines de caractères, « … » si c'est coupé.
fn abreger(lignes: &[String]) -> Option<String> {
    if lignes.is_empty() {
        return None;
    }
    let mut gardees = lignes
        .iter()
        .take(NOTES_LIGNES_MAX)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    let mut coupe = lignes.len() > NOTES_LIGNES_MAX;
    if gardees.chars().count() > NOTES_CARACTERES_MAX {
        gardees = gardees
            .chars()
            .take(NOTES_CARACTERES_MAX)
            .collect::<String>()
            .trim_end()
            .to_owned();
        coupe = true;
    }
    Some(if coupe { format!("{gardees} …") } else { gardees })
}

// ─── winget lui-même ─────────────────────────────────────────────────────────────────────────────────────────────

/// Un identifiant ou une source : des caractères imprimables sans espace, sans guillemet et ne commençant pas par un
/// tiret (que winget lirait comme une option).
#[must_use]
pub fn argument_sur(texte: &str) -> bool {
    !texte.is_empty()
        && texte.chars().count() <= 200
        && !texte.starts_with('-')
        && !texte
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\'' || c == '…')
}

/// Où winget est installé : le dossier du paquet de Windows, que seuls les administrateurs modifient.
fn trouver_winget() -> Issue<PathBuf> {
    use windows::ApplicationModel::Package;
    use windows::Management::Deployment::PackageManager;
    use windows::core::HSTRING;

    let introuvable = || {
        "winget est introuvable : installe « Programme d'installation d'application » (App Installer) depuis le \
         Microsoft Store."
            .to_owned()
    };
    let programmes = aria_pc::inventaire::programmes().ok_or_else(introuvable)?;
    let dossier_des_applis = programmes.join("WindowsApps");
    let paquets = PackageManager::new()
        .and_then(|m| {
            m.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(FAMILLE))
        })
        .map_err(|_| introuvable())?;
    paquets
        .into_iter()
        .filter_map(|p: Package| {
            p.InstalledPath()
                .ok()
                .map(|c| PathBuf::from(c.display().to_string()))
        })
        .map(|d| d.join("winget.exe"))
        // Seul un winget rangé dans le dossier des applications de Windows est lancé avec les droits de l'appli.
        .find(|exe| exe.starts_with(&dossier_des_applis) && exe.is_file())
        .ok_or_else(introuvable)
}

/// Lance winget et rend son code de sortie et ce qu'il a écrit ; `au_fil` reçoit chaque morceau au fur et à mesure.
fn lancer(arguments: &[&str], delai: Duration, au_fil: &mut dyn FnMut(&str)) -> Issue<(i32, String)> {
    let winget = trouver_winget()?;
    let commande = crate::windows_reel::programme_du_profil(winget)?;
    let mut sortie = String::new();
    let code = crate::windows_reel::lancer_un_chemin_en_continu(
        commande,
        "winget",
        arguments,
        delai,
        &mut |ligne| {
            if sortie.len() < 256 * 1024 {
                sortie.push_str(ligne);
                sortie.push('\n');
            }
            au_fil(ligne);
        },
    )?;
    Ok((code, sortie))
}

/// Un paquet qui a une mise à jour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paquet {
    pub id: String,
    pub nom: String,
    /// `None` : winget ne connaît pas la version installée.
    pub installee: Option<String>,
    pub disponible: String,
    pub source: Option<String>,
    pub raison: String,
    /// La version installée est inconnue : la mise à jour peut réinstaller la même.
    pub inconnue: bool,
    pub par_defaut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ignore {
    pub nom: String,
    pub raison: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recherche {
    pub paquets: Vec<Paquet>,
    pub ignores: Vec<Ignore>,
}

/// Fait de la ligne d'un tableau un paquet proposé, ou la raison pour laquelle elle ne l'est pas.
fn proposer(ligne: Ligne) -> Result<Paquet, Ignore> {
    if let Some((_, raison)) = EXCLUS.iter().find(|(id, _)| id.eq_ignore_ascii_case(&ligne.id)) {
        return Err(Ignore {
            nom: ligne.nom,
            raison: (*raison).to_owned(),
        });
    }
    if ligne.id.ends_with('…') {
        return Err(Ignore {
            nom: ligne.nom,
            raison: "Identifiant tronqué par winget : mets-la à jour depuis l'application elle-même."
                .to_owned(),
        });
    }
    if !argument_sur(&ligne.id) || ligne.source.as_deref().is_some_and(|s| !argument_sur(s)) {
        return Err(Ignore {
            nom: ligne.nom,
            raison: "Identifiant ou source illisible : mets-la à jour depuis l'application elle-même."
                .to_owned(),
        });
    }
    let inconnue = !ligne.version.chars().any(|c| c.is_ascii_digit());
    Ok(Paquet {
        raison: if inconnue {
            "winget ne connaît pas la version installée : la mise à jour peut réinstaller la même version."
                .to_owned()
        } else {
            format!("Nouvelle version proposée par winget ({}).", ligne.id)
        },
        installee: (!inconnue).then_some(ligne.version),
        id: ligne.id,
        nom: ligne.nom,
        disponible: ligne.disponible,
        source: ligne.source,
        inconnue,
        par_defaut: !inconnue,
    })
}

/// Ce que winget propose de mettre à jour. Bloquant (jusqu'à 3 minutes) : hors du fil de la fenêtre.
///
/// # Errors
/// winget est introuvable, ne répond pas ou échoue : la raison, en français.
pub fn chercher() -> Result<Recherche, String> {
    let (code, sortie) = lancer(
        &[
            "upgrade",
            "--include-unknown",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
        DELAI_DE_LA_RECHERCHE,
        &mut |_| {},
    )?;
    let Some(tableau) = lire_le_tableau(&sortie) else {
        // Rien à mettre à jour : ni tableau, ni erreur.
        return match u32::from_ne_bytes(code.to_ne_bytes()) {
            0 | 0x8A15_0014 | 0x8A15_002B => Ok(Recherche::default()),
            autre => Err(format!(
                "winget a échoué (code 0x{autre:08X}) : {}",
                dernier_message(&sortie)
            )),
        };
    };
    let mut recherche = Recherche {
        paquets: Vec::new(),
        ignores: tableau
            .illisibles
            .into_iter()
            .map(|nom| Ignore {
                nom,
                raison: "Ligne illisible dans la réponse de winget.".to_owned(),
            })
            .collect(),
    };
    for ligne in tableau.lignes {
        match proposer(ligne) {
            Ok(p) => recherche.paquets.push(p),
            Err(i) => recherche.ignores.push(i),
        }
    }
    Ok(recherche)
}

/// Les notes de version de la nouvelle version d'un paquet (`winget show`). Rien en cas d'échec.
#[must_use]
pub fn notes(id: &str, source: Option<&str>) -> Notes {
    if !argument_sur(id) || source.is_some_and(|s| !argument_sur(s)) {
        return Notes::default();
    }
    let mut arguments = vec!["show", "--id", id, "--exact"];
    if let Some(s) = source {
        arguments.extend(["--source", s]);
    }
    arguments.extend(["--accept-source-agreements", "--disable-interactivity"]);
    match lancer(&arguments, DELAI_DES_NOTES, &mut |_| {}) {
        Ok((0, sortie)) => lire_les_notes(&sortie),
        _ => Notes::default(),
    }
}

/// Ce qu'une mise à jour a donné.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resultat {
    pub id: String,
    pub nom: String,
    pub statut: Statut,
    pub erreur: Option<String>,
    pub redemarrage: bool,
}

/// Ce que reçoit l'appli pendant une installation : (faits, total, texte, avancement du paquet en cours).
pub type Avance<'a> = &'a mut dyn FnMut(usize, usize, &str, Option<f64>);

/// Installe les paquets de ces identifiants, dans l'ordre. `progression` reçoit (faits, total, texte, avancement) ;
/// `annule` arrête avant le paquet suivant. Les identifiants sont retrouvés dans une nouvelle recherche de winget :
/// ce que la page envoie ne sert qu'à choisir.
///
/// # Errors
/// winget est introuvable ou ne répond pas à la recherche.
pub fn installer(
    ids: &[String],
    progression: Avance<'_>,
    annule: &dyn Fn() -> bool,
) -> Result<Vec<Resultat>, String> {
    let recherche = chercher()?;
    let mut resultats = Vec::new();
    for (rang, id) in ids.iter().enumerate() {
        let Some(paquet) = recherche.paquets.iter().find(|p| p.id == *id) else {
            resultats.push(Resultat {
                id: id.clone(),
                nom: id.clone(),
                statut: Statut::DejaAJour,
                erreur: Some("winget ne la propose plus : elle est peut-être déjà à jour.".to_owned()),
                redemarrage: false,
            });
            continue;
        };
        if annule() {
            resultats.push(Resultat {
                id: paquet.id.clone(),
                nom: paquet.nom.clone(),
                statut: Statut::Annulee,
                erreur: None,
                redemarrage: false,
            });
            continue;
        }
        progression(rang, ids.len(), &format!("{} : préparation…", paquet.nom), None);
        let mut arguments = vec![
            "upgrade",
            "--id",
            paquet.id.as_str(),
            "--exact",
            "--silent",
            "--include-unknown",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ];
        if let Some(source) = paquet.source.as_deref() {
            arguments.extend(["--source", source]);
        }
        let mut avancement = Avancement::default();
        let nom = paquet.nom.clone();
        let issue = lancer(&arguments, DELAI_DE_L_INSTALLATION, &mut |morceau| {
            if let Some((texte, fraction)) = avancement.lire(morceau) {
                progression(rang, ids.len(), &format!("{nom} : {texte}"), fraction);
            }
        });
        resultats.push(match issue {
            Ok((code, sortie)) => {
                let (statut, redemarrage, erreur) = interpreter_le_code(code, &sortie);
                Resultat {
                    id: paquet.id.clone(),
                    nom: paquet.nom.clone(),
                    statut,
                    erreur,
                    redemarrage,
                }
            }
            Err(e) => Resultat {
                id: paquet.id.clone(),
                nom: paquet.nom.clone(),
                statut: Statut::Echec,
                erreur: Some(e),
                redemarrage: false,
            },
        });
    }
    progression(ids.len(), ids.len(), "Terminé", None);
    Ok(resultats)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRANCAIS: &str = "\
\u{1b}[1m-\r   \r\
Nom                            ID                                     Version  Disponible Source\r\n\
------------------------------------------------------------------------------------------------\r\n\
Blender                        BlenderFoundation.Blender              5.3.0    5.3.1      winget\r\n\
GitHub CLI                     GitHub.cli                             2.106.0  2.106.1    winget\r\n\
Visual Studio Build Tools 2022 Microsoft.VisualStudio.2022.BuildTool… 17.14.45 17.14.46   winget\r\n\
Un truc sans version           Editeur.Truc                           Unknown  2.0        winget\r\n\
3 mises à niveau disponibles.\r\n";

    const ANGLAIS: &str = "\
Name      Id             Version Available Source\n\
-------------------------------------------------\n\
Git       Git.Git        2.45.0  2.46.0    winget\n\
\n\
The following packages have an upgrade available, but require explicit targeting for upgrade:\n\
Name   Id        Version Available\n\
-----------------------------------\n\
Autre  Aut.Re    1.0     2.0\n";

    #[test]
    fn le_tableau_francais_se_lit_avec_son_animation_et_son_bilan() {
        let t = lire_le_tableau(FRANCAIS).unwrap();
        assert_eq!(t.lignes.len(), 4, "{t:?}");
        assert_eq!(
            t.lignes[0],
            Ligne {
                nom: "Blender".to_owned(),
                id: "BlenderFoundation.Blender".to_owned(),
                version: "5.3.0".to_owned(),
                disponible: "5.3.1".to_owned(),
                source: Some("winget".to_owned()),
            }
        );
        assert!(t.illisibles.is_empty());
        assert_eq!(t.lignes[2].id, "Microsoft.VisualStudio.2022.BuildTool…");
    }

    #[test]
    fn seul_le_premier_tableau_compte_et_la_source_peut_manquer() {
        let t = lire_le_tableau(ANGLAIS).unwrap();
        assert_eq!(t.lignes.len(), 1);
        assert_eq!(t.lignes[0].id, "Git.Git");
        assert!(lire_le_tableau("Aucune mise à jour disponible.").is_none());
        assert!(lire_le_tableau("").is_none());
    }

    #[test]
    fn les_caracteres_larges_ne_decalent_pas_les_colonnes() {
        let sortie = "\
Nom        ID         Version Disponible Source\n\
----------------------------------------------\n\
微信       Tencent.WX 3.9     3.10       winget\n\
Autre      Aut.Re     1.0     2.0        winget\n";
        let t = lire_le_tableau(sortie).unwrap();
        assert_eq!(t.lignes.len(), 2, "{t:?}");
        assert_eq!(t.lignes[0].id, "Tencent.WX");
        assert_eq!(t.lignes[0].version, "3.9");
    }

    #[test]
    fn une_ligne_douteuse_n_est_pas_proposee() {
        let sortie = "\
Nom      ID        Version Disponible Source\n\
------------------------------------------\n\
Bonne    A.B       1.0     2.0        winget\n\
Mauvaise C.D E     1.0     inconnu    winget\n";
        let t = lire_le_tableau(sortie).unwrap();
        assert_eq!(t.lignes.len(), 1);
        assert_eq!(t.illisibles, ["Mauvaise"]);
    }

    #[test]
    fn la_recherche_exclut_ce_qui_ne_doit_pas_etre_propose_et_decoche_l_inconnu() {
        let t = lire_le_tableau(FRANCAIS).unwrap();
        let (proposes, ignores): (Vec<_>, Vec<_>) =
            t.lignes.into_iter().map(proposer).partition(Result::is_ok);
        let proposes: Vec<Paquet> = proposes.into_iter().map(Result::unwrap).collect();
        let ignores: Vec<Ignore> = ignores.into_iter().map(Result::unwrap_err).collect();
        assert_eq!(proposes.len(), 3);
        assert_eq!(ignores.len(), 1);
        assert!(ignores[0].raison.contains("tronqué"));
        let inconnu = proposes.iter().find(|p| p.id == "Editeur.Truc").unwrap();
        assert!(inconnu.inconnue && !inconnu.par_defaut && inconnu.installee.is_none());
        assert!(proposes.iter().filter(|p| !p.inconnue).all(|p| p.par_defaut));
        let installateur = Ligne {
            nom: "App Installer".to_owned(),
            id: "Microsoft.AppInstaller".to_owned(),
            version: "1.0".to_owned(),
            disponible: "2.0".to_owned(),
            source: None,
        };
        assert!(
            proposer(installateur)
                .unwrap_err()
                .raison
                .contains("Microsoft Store")
        );
    }

    #[test]
    fn les_codes_de_winget_se_traduisent() {
        let code = |hex: u32| i32::from_ne_bytes(hex.to_ne_bytes());
        assert_eq!(interpreter_le_code(0, ""), (Statut::Installee, false, None));
        assert_eq!(interpreter_le_code(code(0x8A15_010B), "").0, Statut::Installee);
        assert!(interpreter_le_code(code(0x8A15_010B), "").1);
        assert_eq!(interpreter_le_code(code(0x8A15_002B), "").0, Statut::DejaAJour);
        assert!(
            interpreter_le_code(code(0x8A15_0101), "")
                .2
                .unwrap()
                .contains("ferme-la")
        );
        assert!(
            interpreter_le_code(code(0x8A15_008E), "")
                .2
                .unwrap()
                .contains("autre type d'installateur")
        );
        let (statut, _, message) =
            interpreter_le_code(code(0x8A15_9999), "ligne\nErreur : le disque est plein\n");
        assert_eq!(statut, Statut::Echec);
        let message = message.unwrap();
        assert!(
            message.contains("0x8A159999") && message.contains("le disque est plein"),
            "{message}"
        );
    }

    #[test]
    fn l_avancement_suit_le_telechargement_puis_l_installation() {
        let mut a = Avancement::default();
        assert_eq!(a.lire("-"), None);
        let (texte, fraction) = a.lire("  ██████▒▒▒▒  45,2 MB / 98,1 MB").unwrap();
        assert!(texte.starts_with("Téléchargement · 46 %"), "{texte}");
        assert!(fraction.is_some_and(|f| (f - 0.46).abs() < 0.01));
        let (texte, _) = a.lire("  ██████████  98.1 MB / 98.1 MB").unwrap();
        assert!(texte.contains("100 %"), "{texte}");
        assert_eq!(
            a.lire("Installation de Truc 1.0…").unwrap().0,
            "Installation en cours…"
        );
        assert_eq!(
            a.lire("Autre ligne"),
            None,
            "l'installateur n'est annoncé qu'une fois"
        );
        let (texte, _) = a.lire("  ████▒▒▒▒▒▒  60%").unwrap();
        assert_eq!(texte, "Installation · 60 %");
        assert_eq!(
            Avancement::default().lire("  ████▒▒▒▒▒▒  60%").unwrap().0,
            "Progression · 60 %"
        );
    }

    #[test]
    fn les_notes_de_version_se_lisent_en_francais_et_en_anglais() {
        let fr = "Trouvé Truc [Editeur.Truc]\r\n\
                  Version : 2.0\r\n\
                  URL des notes de publication : https://exemple.fr/notes\r\n\
                  Notes de publication :\r\n  - Corrige un plantage\r\n  - Nouvelle interface\r\n\r\n  Suite du bloc\r\n\
                  Installateur :\r\n  Type : exe\r\n";
        let n = lire_les_notes(fr);
        assert_eq!(n.adresse.as_deref(), Some("https://exemple.fr/notes"));
        assert_eq!(
            n.texte.as_deref(),
            Some("- Corrige un plantage\n- Nouvelle interface\nSuite du bloc")
        );
        let en = "Release Notes: Un seul mot\nRelease Notes Url: file:///c:/x.exe\n";
        let n = lire_les_notes(en);
        assert_eq!(n.texte.as_deref(), Some("Un seul mot"));
        assert_eq!(n.adresse, None, "une adresse locale n'est jamais gardée");
        let long: String = (0..20).map(|i| format!("  ligne {i}\n")).collect();
        let n = lire_les_notes(&format!("Release Notes:\n{long}"));
        assert!(n.texte.unwrap().ends_with(" …"));
        assert_eq!(lire_les_notes("rien"), Notes::default());
    }

    #[test]
    fn un_identifiant_ne_devient_jamais_une_option_de_winget() {
        for sur in [
            "Git.Git",
            "ARP\\Machine\\X64\\Truc",
            "Microsoft.VisualStudio.2022.BuildTools",
        ] {
            assert!(argument_sur(sur), "{sur}");
        }
        for dangereux in [
            "",
            "--source",
            "-h",
            "a b",
            "a\"b",
            "tronqué…",
            "a\nb",
            &"x".repeat(201),
        ] {
            assert!(!argument_sur(dangereux), "{dangereux:?}");
        }
    }

    /// Lance le vrai winget de ce PC, sans rien installer : `cargo test -p aria-reglages -- --ignored --nocapture winget`.
    #[test]
    #[ignore = "interroge winget sur le PC"]
    fn le_vrai_winget_repond() {
        let r = chercher().expect("winget répond");
        for p in &r.paquets {
            println!(
                "{} · {} · {:?} → {} · {:?} · coché {}",
                p.nom, p.id, p.installee, p.disponible, p.source, p.par_defaut
            );
        }
        for i in &r.ignores {
            println!("ignoré : {} · {}", i.nom, i.raison);
        }
        if let Some(p) = r.paquets.first() {
            println!("notes de {} : {:?}", p.id, notes(&p.id, p.source.as_deref()));
        }
    }
}
