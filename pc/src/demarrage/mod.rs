//! Ce qui se lance à l'ouverture de session : programmes (clés `Run`, dossiers Démarrage) et applications du Store.
//! Ici le modèle et la lecture des textes ; la lecture de Windows est dans `scan`.

#[cfg(windows)]
pub(crate) mod scan;

use serde::Serialize;

/// Là où Windows range « activé » ou « désactivé » pour les programmes.
pub const APPROUVES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const MODELE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel";
/// L'état des tâches de démarrage des applications du Store (compte courant).
pub const TACHES_DU_STORE: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

/// Les états d'une tâche de démarrage du Store (énumération documentée `StartupTaskState`).
pub const TACHE_DESACTIVEE: u32 = 0;
pub const TACHE_DESACTIVEE_PAR_L_UTILISATEUR: u32 = 1;
pub const TACHE_ACTIVEE: u32 = 2;
pub const TACHE_ACTIVEE_PAR_STRATEGIE: u32 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    Utilisateur,
    Machine,
    Machine32,
    DossierUtilisateur,
    DossierCommun,
    Store,
}

impl Source {
    /// Le mot de l'identifiant du réglage (celui de la 0.30).
    #[must_use]
    pub fn cle(self) -> &'static str {
        match self {
            Self::Utilisateur => "user",
            Self::Machine => "machine",
            Self::Machine32 => "machine32",
            Self::DossierUtilisateur => "userfolder",
            Self::DossierCommun => "commonfolder",
            Self::Store => "store",
        }
    }

    /// Dans la ruche de la machine (tous les comptes) plutôt que celle de l'utilisateur.
    #[must_use]
    pub fn pour_tous(self) -> bool {
        matches!(self, Self::Machine | Self::Machine32 | Self::DossierCommun)
    }

    /// La sous-clé de [`APPROUVES`].
    #[must_use]
    pub fn approbation(self) -> &'static str {
        match self {
            Self::Machine32 => "Run32",
            Self::DossierUtilisateur | Self::DossierCommun => "StartupFolder",
            _ => "Run",
        }
    }
}

/// Un programme lancé à l'ouverture de session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Programme {
    pub source: Source,
    /// Le nom de la valeur du registre, du fichier, ou `famille!tâche` pour le Store.
    pub nom: String,
    pub commande: String,
    pub affiche: String,
    pub actif: bool,
    pub editeur: Option<String>,
}

/// Pilotes audio et composants de sécurité : jamais proposés à la désactivation.
const EDITEURS_GARDES: [&str; 2] = ["realtek semiconductor", "waves audio"];
const DOSSIERS_GARDES: [&str; 2] = [r"\windows defender\", r"\driverstore\filerepository\"];

/// Le nom de fichier d'un chemin Windows.
#[must_use]
pub fn fichier(chemin: &str) -> &str {
    chemin.rsplit(['\\', '/']).next().unwrap_or(chemin)
}

fn entre_guillemets(texte: &str) -> Option<&str> {
    let (dedans, _) = texte.strip_prefix('"')?.split_once('"')?;
    (!dedans.is_empty()).then_some(dedans)
}

/// La position de `motif` dans `texte`, sans tenir compte de la casse (ASCII).
fn trouver(texte: &str, motif: &str) -> Option<usize> {
    texte.to_ascii_lowercase().find(&motif.to_ascii_lowercase())
}

/// L'exécutable d'une ligne de commande, variables d'environnement déjà remplacées.
#[must_use]
pub fn executable(commande: &str) -> Option<&str> {
    let texte = commande.trim();
    if texte.starts_with('"') {
        return entre_guillemets(texte);
    }
    if let Some(fin) = trouver(texte, ".exe").filter(|i| *i > 0) {
        return texte.get(..fin + 4);
    }
    texte.split(' ').next().filter(|m| !m.is_empty())
}

/// La bibliothèque qu'un `rundll32` exécute : c'est elle qui dit de quel logiciel il s'agit.
#[must_use]
pub fn bibliotheque_hebergee(commande: &str) -> Option<&str> {
    let texte = commande.trim();
    let exe = executable(texte)?;
    if !fichier(exe).eq_ignore_ascii_case("rundll32.exe") {
        return None;
    }
    let apres = texte.get(trouver(texte, exe)? + exe.len()..)?;
    let reste = apres.strip_prefix('"').unwrap_or(apres).trim_start();
    let bibliotheque = if reste.starts_with('"') {
        entre_guillemets(reste)?
    } else {
        reste.split(',').next()?.trim()
    };
    (!bibliotheque.is_empty()).then_some(bibliotheque)
}

/// Le programme qu'un lanceur « Squirrel » démarre (`Update.exe --processStart Discord.exe`) : un nom simple.
#[must_use]
pub fn programme_squirrel(commande: &str) -> Option<&str> {
    const OPTION: &str = "--processStart";
    if !fichier(executable(commande)?).eq_ignore_ascii_case("Update.exe") {
        return None;
    }
    let mut reste = commande.get(trouver(commande, OPTION)? + OPTION.len()..)?;
    // « --processStartAndWait ».
    if trouver(reste, "AndWait") == Some(0) {
        reste = reste.get("AndWait".len()..)?;
    }
    let reste = reste.trim_start_matches([' ', '=']);
    let nom = if reste.starts_with('"') {
        entre_guillemets(reste)?
    } else {
        reste.split(' ').next()?
    }
    .trim();
    let simple = !nom.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && nom != "..";
    (!nom.is_empty() && simple).then_some(nom)
}

impl Programme {
    /// Sécurité de Windows et composants de pilotes : montrés par le diagnostic, jamais proposés.
    #[must_use]
    pub fn garde(&self) -> bool {
        if self.nom.eq_ignore_ascii_case("SecurityHealth") {
            return true;
        }
        if self.editeur.as_deref().is_some_and(|e| {
            let e = e.to_ascii_lowercase();
            EDITEURS_GARDES.iter().any(|g| e.starts_with(g))
        }) {
            return true;
        }
        let exe = executable(&self.commande).unwrap_or_default();
        let hebergee = bibliotheque_hebergee(&self.commande).unwrap_or_default();
        DOSSIERS_GARDES
            .iter()
            .any(|d| trouver(exe, d).is_some() || trouver(hebergee, d).is_some())
            || fichier(exe).eq_ignore_ascii_case("SecurityHealthSystray.exe")
    }
}

/// La valeur que le Gestionnaire des tâches écrit : 12 octets, l'état puis la date de désactivation (FILETIME).
#[must_use]
pub fn valeur_approuvee(actif: bool, filetime: u64) -> Vec<u8> {
    let mut valeur = vec![0_u8; 12];
    if let Some(etat) = valeur.first_mut() {
        *etat = if actif { 2 } else { 3 };
    }
    if !actif && let Some(date) = valeur.get_mut(4..) {
        date.copy_from_slice(&filetime.to_le_bytes());
    }
    valeur
}

/// Activé tant que rien ne dit le contraire (premier octet impair : désactivé).
#[must_use]
pub fn approuve(valeur: Option<&[u8]>) -> bool {
    valeur.and_then(<[u8]>::first).is_none_or(|e| e & 1 == 0)
}

/// Une tâche que l'utilisateur peut régler (les stratégies l'emportent sinon).
#[must_use]
pub fn tache_reglable(etat: u32) -> bool {
    matches!(
        etat,
        TACHE_DESACTIVEE | TACHE_DESACTIVEE_PAR_L_UTILISATEUR | TACHE_ACTIVEE
    )
}

#[must_use]
pub fn tache_notee_activee(etat: u32) -> bool {
    matches!(etat, TACHE_ACTIVEE | TACHE_ACTIVEE_PAR_STRATEGIE)
}

/// La tâche démarre-t-elle vraiment ? Activée par son manifeste, elle ne le fait qu'une fois l'application ouverte, ou
/// si l'utilisateur l'a activée lui-même.
#[must_use]
pub fn tache_demarre(etat: u32, appli_ouverte: bool, activee_par_l_utilisateur: bool) -> bool {
    etat == TACHE_ACTIVEE_PAR_STRATEGIE
        || (etat == TACHE_ACTIVEE && (appli_ouverte || activee_par_l_utilisateur))
}

/// « famille!tâche » découpé ; refusé s'il pouvait mener ailleurs dans le registre.
#[must_use]
pub fn decouper_tache(nom: &str) -> Option<(&str, &str)> {
    let (famille, tache) = nom.split_once('!')?;
    let sain = |s: &str| !s.is_empty() && !s.contains('\\');
    (sain(famille) && sain(tache)).then_some((famille, tache))
}

/// La famille d'un paquet d'après son nom complet (`Nom_Version_Arch_Ressource_Editeur`).
#[must_use]
pub fn famille_de(nom_complet: &str) -> Option<String> {
    let parties: Vec<&str> = nom_complet.split('_').collect();
    match parties.as_slice() {
        [nom, _, _, _, editeur] if !nom.is_empty() && !editeur.is_empty() => Some(format!("{nom}_{editeur}")),
        _ => None,
    }
}

/// Ce que le manifeste d'un paquet dit d'une de ses tâches de démarrage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tache {
    pub paquet: String,
    pub nom: String,
    pub nom_du_paquet: String,
    pub editeur: String,
    pub executable: Option<String>,
}

/// Le premier enfant d'un nom donné, quel que soit son espace de noms.
fn enfant<'a, 'b>(noeud: roxmltree::Node<'a, 'b>, nom: &str) -> Option<roxmltree::Node<'a, 'b>> {
    noeud
        .children()
        .find(|e| e.is_element() && e.tag_name().name() == nom)
}

fn attribut(noeud: roxmltree::Node<'_, '_>, nom: &str) -> Option<String> {
    noeud.attribute(nom).map(str::trim).map(str::to_owned)
}

/// La tâche `identifiant` du manifeste ; `None` si le paquet ne la déclare pas. Un manifeste avec DTD est refusé.
#[must_use]
pub fn tache_declaree(manifeste: &str, identifiant: &str) -> Option<Tache> {
    let document = roxmltree::Document::parse(manifeste.trim_start_matches('\u{feff}')).ok()?;
    let paquet = document.root_element();
    paquet
        .descendants()
        .filter(|e| {
            e.tag_name().name() == "Extension"
                && e.attribute("Category")
                    .is_some_and(|c| c.eq_ignore_ascii_case("windows.startupTask"))
        })
        .find_map(|extension| {
            let tache = extension.children().find(|e| {
                e.tag_name().name() == "StartupTask"
                    && e.attribute("TaskId")
                        .is_some_and(|t| t.eq_ignore_ascii_case(identifiant))
            })?;
            let propriete = |nom: &str| {
                enfant(paquet, "Properties")
                    .and_then(|p| enfant(p, nom))
                    .and_then(|e| e.text())
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_owned()
            };
            let application = extension
                .ancestors()
                .find(|e| e.tag_name().name() == "Application");
            Some(Tache {
                paquet: enfant(paquet, "Identity")
                    .and_then(|i| attribut(i, "Name"))
                    .unwrap_or_default(),
                nom: attribut(tache, "DisplayName").unwrap_or_default(),
                nom_du_paquet: propriete("DisplayName"),
                editeur: propriete("PublisherDisplayName"),
                executable: attribut(extension, "Executable")
                    .or_else(|| application.and_then(|a| attribut(a, "Executable"))),
            })
        })
}

/// Les références à essayer pour traduire un « ms-resource: » du manifeste.
#[must_use]
pub fn references_de_ressource(nom_complet: &str, paquet: &str, valeur: &str) -> Vec<String> {
    let Some(cle) = valeur.strip_prefix("ms-resource:").filter(|c| !c.is_empty()) else {
        return Vec::new();
    };
    let reference = |chemin: String| format!("@{{{nom_complet}?ms-resource:{chemin}}}");
    if cle.starts_with("//") {
        vec![reference(cle.to_owned())]
    } else if cle.starts_with('/') {
        vec![reference(format!("//{paquet}{cle}"))]
    } else {
        vec![
            reference(format!("//{paquet}/Resources/{cle}")),
            reference(format!("//{paquet}/{cle}")),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programme(nom: &str, commande: &str, editeur: &str) -> Programme {
        Programme {
            nom: nom.to_owned(),
            commande: commande.to_owned(),
            editeur: Some(editeur.to_owned()),
            ..Programme::default()
        }
    }

    #[test]
    fn la_securite_et_les_pilotes_ne_sont_jamais_proposes() {
        for (nom, commande, editeur) in [
            (
                "SecurityHealth",
                r"C:\windows\system32\SecurityHealthSystray.exe",
                "Microsoft Corporation",
            ),
            (
                "RtkAudUService",
                r#""C:\windows\System32\DriverStore\FileRepository\realtek.inf_amd64_d4\RtkAudUService64.exe" -background"#,
                "Realtek Semiconductor",
            ),
            (
                "WavesSvc",
                r#""C:\windows\System32\DriverStore\FileRepository\waves.inf_amd64_33\WavesSvc64.exe" -Jack"#,
                "Waves Audio Ltd.",
            ),
            (
                "RtkAudUService",
                r#""C:\Program Files\Realtek\Audio\RtkAudUService64.exe""#,
                "Realtek Semiconductor",
            ),
            (
                "IntelHelper",
                r"C:\Windows\system32\rundll32.exe C:\Windows\System32\DriverStore\FileRepository\iigd.inf_amd64_1\helper.dll,Run",
                "Microsoft Corporation",
            ),
        ] {
            assert!(programme(nom, commande, editeur).garde(), "{nom}");
        }
        for (nom, commande) in [
            (
                "Opera GX",
                r#""C:\Users\u\AppData\Local\Programs\Opera GX\assistant\browser_assistant.exe""#,
            ),
            (
                "SteelSeriesGG",
                r#""C:\Program Files\SteelSeries\GG\SteelSeriesGGEZ.exe" -dataPath="C:\ProgramData""#,
            ),
            (
                "Logitech",
                r"C:\Windows\system32\rundll32.exe C:\Windows\System32\LogiLDA.dll,LogiFetch",
            ),
            (
                "OneDrive",
                r#""C:\Program Files\Microsoft OneDrive\OneDrive.exe" /background"#,
            ),
            (
                "Discord",
                r"C:\Users\u\AppData\Local\Discord\Update.exe --processStart Discord.exe",
            ),
        ] {
            assert!(
                !programme(nom, commande, "Microsoft Corporation").garde(),
                "{nom}"
            );
        }
    }

    #[test]
    fn la_bibliotheque_d_un_rundll32_se_retrouve() {
        for (commande, attendu) in [
            (
                r"C:\Windows\system32\rundll32.exe C:\Windows\System32\LogiLDA.dll,LogiFetch",
                Some(r"C:\Windows\System32\LogiLDA.dll"),
            ),
            (
                r#""C:\Windows\System32\rundll32.exe" "C:\Program Files\Outil\outil.dll",Start /x"#,
                Some(r"C:\Program Files\Outil\outil.dll"),
            ),
            (r"rundll32.exe C:\a.dll", Some(r"C:\a.dll")),
            (
                r#""C:\Program Files\1Password\app\8\1Password.exe" --silent"#,
                None,
            ),
            (r"C:\Windows\system32\rundll32.exe", None),
        ] {
            assert_eq!(bibliotheque_hebergee(commande), attendu, "{commande}");
        }
    }

    #[test]
    fn un_lanceur_squirrel_designe_un_nom_de_fichier_simple() {
        let lanceur = r"C:\Users\u\AppData\Local\Discord\Update.exe";
        assert_eq!(
            programme_squirrel(&format!("{lanceur} --processStart Discord.exe")),
            Some("Discord.exe")
        );
        assert_eq!(
            programme_squirrel(&format!(r#"{lanceur} --processStartAndWait="A B.exe""#)),
            Some("A B.exe")
        );
        assert_eq!(
            programme_squirrel(&format!(r"{lanceur} --processStart ..\..\x.exe")),
            None
        );
        assert_eq!(programme_squirrel(r"C:\x\Autre.exe --processStart a.exe"), None);
    }

    #[test]
    fn la_valeur_du_gestionnaire_des_taches() {
        let coupe = valeur_approuvee(false, 0x0102_0304_0506_0708);
        assert_eq!(coupe, [3, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1]);
        assert!(!approuve(Some(&coupe)));
        assert!(approuve(Some(&valeur_approuvee(true, 9))));
        assert!(approuve(None) && approuve(Some(&[])));
    }

    #[test]
    fn les_etats_d_une_tache_du_store() {
        assert!(tache_demarre(TACHE_ACTIVEE, true, false));
        assert!(tache_demarre(TACHE_ACTIVEE, false, true));
        assert!(!tache_demarre(TACHE_ACTIVEE, false, false));
        assert!(!tache_demarre(TACHE_DESACTIVEE_PAR_L_UTILISATEUR, true, true));
        assert!(tache_demarre(TACHE_ACTIVEE_PAR_STRATEGIE, false, false));
        assert!(tache_reglable(TACHE_DESACTIVEE) && !tache_reglable(3) && !tache_reglable(4));
    }

    #[test]
    fn un_nom_de_tache_ne_mene_pas_ailleurs() {
        assert_eq!(decouper_tache("Famille!Tache"), Some(("Famille", "Tache")));
        for faux in [
            "SansSeparateur",
            "!Tache",
            "Famille!",
            r"Famille\Ailleurs!Tache",
            r"Famille!Tache\Ailleurs",
        ] {
            assert_eq!(decouper_tache(faux), None, "{faux}");
        }
        assert_eq!(
            famille_de("Claude_5.1.0.0_x64__abc").as_deref(),
            Some("Claude_abc")
        );
        for faux in [
            "PasUnPaquet",
            "Trop_de_parties_dans_ce_nom_la",
            "_1.0_x64__editeur",
        ] {
            assert_eq!(famille_de(faux), None, "{faux}");
        }
    }

    const MANIFESTE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
      <Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
               xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10">
        <Identity Name="AppUp.IntelArcSoftware" Version="26.36" />
        <Properties>
          <DisplayName>Intel Graphics Software</DisplayName>
          <PublisherDisplayName>INTEL CORP</PublisherDisplayName>
        </Properties>
        <Applications>
          <Application Id="App" Executable="App\Principal.exe">
            <Extensions>
              <desktop:Extension Category="windows.startupTask" Executable="VFS\Intel\Logiciel.exe">
                <desktop:StartupTask TaskId="Demarrage" Enabled="true" DisplayName="Intel Graphics" />
              </desktop:Extension>
            </Extensions>
          </Application>
        </Applications>
      </Package>"#;

    #[test]
    fn le_manifeste_donne_le_nom_l_editeur_et_l_executable() {
        let tache = tache_declaree(MANIFESTE, "demarrage").unwrap();
        assert_eq!(tache.paquet, "AppUp.IntelArcSoftware");
        assert_eq!(tache.nom, "Intel Graphics");
        assert_eq!(tache.editeur, "INTEL CORP");
        assert_eq!(tache.executable.as_deref(), Some(r"VFS\Intel\Logiciel.exe"));
        assert_eq!(tache_declaree(MANIFESTE, "PersistedTitleBarData"), None);
        assert_eq!(
            tache_declaree("<!DOCTYPE x [<!ENTITY a \"b\">]><Package/>", "Demarrage"),
            None
        );
    }

    #[test]
    fn les_ressources_du_manifeste_se_traduisent_par_reference() {
        assert_eq!(
            references_de_ressource("P_1", "P", "ms-resource:Nom"),
            [
                "@{P_1?ms-resource://P/Resources/Nom}",
                "@{P_1?ms-resource://P/Nom}"
            ]
        );
        assert_eq!(
            references_de_ressource("P_1", "P", "ms-resource:/A/B"),
            ["@{P_1?ms-resource://P/A/B}"]
        );
        assert!(references_de_ressource("P_1", "P", "Nom simple").is_empty());
    }
}
