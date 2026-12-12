//! Les applications préinstallées et de promotion : retirées pour le compte courant seulement. Les noms de paquets
//! sont écrits ici ; rien de ce qui vient de dehors ne désigne ce qu'on retire.

use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::systeme::{Issue, Ruche, Systeme};

/// Les paquets installés pour ce compte, tels que Windows les range.
const PAQUETS: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
const INSTALLEE: &str = "installed";
const RETIREE: &str = "removed";

/// Les noms complets des paquets installés dont le nom est l'un de ceux donnés.
pub(crate) fn installes(systeme: &dyn Systeme, noms: &[&str]) -> Vec<String> {
    systeme
        .sous_cles(Ruche::Utilisateur, PAQUETS)
        .into_iter()
        .filter(|complet| {
            let complet = complet.to_ascii_lowercase();
            noms.iter()
                .any(|n| complet.starts_with(&format!("{}_", n.to_ascii_lowercase())))
        })
        .collect()
}

fn etat(installee: bool) -> Valeur {
    if installee {
        Valeur::nouvelle(INSTALLEE, "Installée")
    } else {
        Valeur::nouvelle(RETIREE, "Désinstallée")
    }
}

/// Une application à retirer.
pub(crate) struct Application {
    pub(crate) fiche: Fiche,
    pub(crate) paquets: &'static [&'static str],
    pub(crate) description: &'static str,
    /// Ce qu'on cherche dans le Store pour la remettre.
    pub(crate) recherche: &'static str,
}

impl Reglage for Application {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        installes(systeme, self.paquets)
            .is_empty()
            .then(|| "Non installée".to_owned())
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(etat(!installes(systeme, self.paquets).is_empty()))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: etat(false),
            motif: self.description.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        matches!(brut, INSTALLEE | RETIREE).then(|| etat(brut == INSTALLEE).affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        match brut {
            RETIREE => installes(systeme, self.paquets)
                .iter()
                .try_for_each(|p| systeme.retirer_paquet(p)),
            // Une application ne se réinstalle que depuis le Store : on l'y mène.
            INSTALLEE => {
                systeme.ouvrir_le_store(self.recherche)?;
                Err(format!(
                    "Le Microsoft Store vient de s'ouvrir sur « {} » : clique sur « Installer » pour finir la restauration.",
                    self.fiche.nom
                ))
            }
            _ => Err(format!("Valeur inattendue : {brut}")),
        }
    }
}

type Entree = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// Clé, nom, description, recherche du Store, paquets.
const APPLIS: [Entree; 33] = [
    (
        "clipchamp",
        "Clipchamp",
        "Montage vidéo de Microsoft",
        "Clipchamp",
        &["Clipchamp.Clipchamp"],
    ),
    (
        "news",
        "Microsoft Actualités",
        "Fil d'actualités MSN",
        "Microsoft News",
        &["Microsoft.BingNews"],
    ),
    (
        "weather",
        "Météo MSN",
        "Prévisions météo",
        "MSN Weather",
        &["Microsoft.BingWeather"],
    ),
    (
        "solitaire",
        "Microsoft Solitaire Collection",
        "Jeux de cartes, avec publicités",
        "Microsoft Solitaire Collection",
        &["Microsoft.MicrosoftSolitaireCollection"],
    ),
    (
        "tips",
        "Astuces",
        "Conseils de prise en main de Windows",
        "Microsoft Tips",
        &["Microsoft.Getstarted"],
    ),
    (
        "feedback",
        "Hub de commentaires",
        "Envoi de commentaires à Microsoft",
        "Feedback Hub",
        &["Microsoft.WindowsFeedbackHub"],
    ),
    (
        "gethelp",
        "Obtenir de l'aide",
        "Assistance Microsoft, aussi utilisée par certains utilitaires de résolution des problèmes",
        "Get Help",
        &["Microsoft.GetHelp"],
    ),
    (
        "todo",
        "Microsoft To Do",
        "Listes de tâches",
        "Microsoft To Do",
        &["Microsoft.Todos"],
    ),
    (
        "outlook",
        "Outlook (nouveau)",
        "Messagerie et calendrier",
        "Outlook for Windows",
        &["Microsoft.OutlookForWindows"],
    ),
    (
        "teams",
        "Microsoft Teams",
        "Conversations et réunions",
        "Microsoft Teams",
        &["MSTeams", "MicrosoftTeams"],
    ),
    (
        "family",
        "Microsoft Family Safety",
        "Contrôle parental",
        "Microsoft Family Safety",
        &["MicrosoftCorporationII.MicrosoftFamily"],
    ),
    (
        "office",
        "Microsoft 365 Copilot",
        "Lanceur des applications Office (ex-« Microsoft 365 »)",
        "Microsoft 365 Copilot",
        &["Microsoft.MicrosoftOfficeHub"],
    ),
    (
        "powerautomate",
        "Power Automate",
        "Automatisation de tâches",
        "Power Automate",
        &["Microsoft.PowerAutomateDesktop"],
    ),
    (
        "maps",
        "Cartes",
        "Cartes et itinéraires Windows",
        "Windows Maps",
        &["Microsoft.WindowsMaps"],
    ),
    (
        "bingsearch",
        "Recherche Bing",
        "Application de recherche Bing",
        "Bing",
        &["Microsoft.BingSearch"],
    ),
    (
        "linkedin",
        "LinkedIn",
        "Réseau professionnel",
        "LinkedIn",
        &["7EE7776C.LinkedInforWindows"],
    ),
    (
        "devhome",
        "Dev Home",
        "Tableau de bord pour développeurs",
        "Dev Home",
        &["Microsoft.Windows.DevHome"],
    ),
    (
        "cortana",
        "Cortana",
        "Ancien assistant vocal de Windows",
        "Cortana",
        &["Microsoft.549981C3F5F10"],
    ),
    (
        "phonelink",
        "Mobile connecté",
        "Lien entre ton téléphone et le PC",
        "Phone Link",
        &["Microsoft.YourPhone"],
    ),
    (
        "quickassist",
        "Assistance rapide",
        "Prise de contrôle à distance du PC ; très utilisée par les arnaques au faux support technique",
        "Quick Assist",
        &["MicrosoftCorporationII.QuickAssist"],
    ),
    // Anciennes installations : applications abandonnées ou remplacées par Microsoft.
    (
        "filmstv",
        "Films et TV",
        "Ancien lecteur vidéo, remplacé par le Lecteur multimédia",
        "Films & TV",
        &["Microsoft.ZuneVideo"],
    ),
    (
        "mail",
        "Courrier et Calendrier",
        "Abandonné par Microsoft fin 2024, remplacé par Outlook",
        "Mail and Calendar",
        &["microsoft.windowscommunicationsapps"],
    ),
    (
        "people",
        "Contacts",
        "Ancien carnet d'adresses de Windows",
        "Microsoft People",
        &["Microsoft.People"],
    ),
    (
        "skype",
        "Skype",
        "Service fermé par Microsoft en mai 2025",
        "Skype",
        &["Microsoft.SkypeApp"],
    ),
    // Applications tierces installées en promotion sur les PC neufs.
    (
        "spotify",
        "Spotify",
        "Installée en promotion par Windows",
        "Spotify",
        &["SpotifyAB.SpotifyMusic"],
    ),
    (
        "disney",
        "Disney+",
        "Installée en promotion par Windows",
        "Disney+",
        &["Disney.37853FC22B2CE"],
    ),
    (
        "netflix",
        "Netflix",
        "Installée en promotion par Windows",
        "Netflix",
        &["4DF9E0F8.Netflix"],
    ),
    (
        "primevideo",
        "Prime Video",
        "Installée en promotion par Windows",
        "Prime Video",
        &["AmazonVideo.PrimeVideo"],
    ),
    (
        "tiktok",
        "TikTok",
        "Installée en promotion par Windows",
        "TikTok",
        &["BytedancePte.Ltd.TikTok"],
    ),
    (
        "candycrush",
        "Candy Crush",
        "Jeux installés en promotion par Windows",
        "Candy Crush",
        &[
            "king.com.CandyCrushSaga",
            "king.com.CandyCrushSodaSaga",
            "king.com.CandyCrushFriends",
        ],
    ),
    (
        "facebook",
        "Facebook",
        "Installée en promotion par Windows",
        "Facebook",
        &["FACEBOOK.FACEBOOK"],
    ),
    (
        "instagram",
        "Instagram",
        "Installée en promotion par Windows",
        "Instagram",
        &["Facebook.Instagram"],
    ),
    (
        "whatsapp",
        "WhatsApp",
        "Messagerie souvent installée en promotion par Windows",
        "WhatsApp",
        &["5319275A.WhatsAppDesktop"],
    ),
];

/// Les applications présentes sur ce PC, cachées sinon ; aucune n'est cochée d'office.
pub(crate) fn reglages() -> Vec<Box<dyn Reglage>> {
    APPLIS
        .iter()
        .map(|(cle, nom, description, recherche, paquets)| {
            let mut fiche = Fiche::nouvelle(format!("apps.{cle}"), *nom, Categorie::Applis);
            fiche.coche = false;
            fiche.cache_si_sans_objet = true;
            Box::new(Application {
                fiche,
                paquets,
                description,
                recherche,
            }) as Box<dyn Reglage>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faux::Faux;
    use crate::moteur::planifier;
    use crate::systeme::Donnee;

    fn avec(paquet: &str) -> Faux {
        let faux = Faux::default();
        faux.poser(
            Ruche::Utilisateur,
            &format!(r"{PAQUETS}\{paquet}"),
            "PackageRootFolder",
            Donnee::Texte(String::new()),
        );
        faux
    }

    #[test]
    fn seule_une_application_installee_est_proposee_puis_retiree() {
        let faux = avec("Microsoft.BingNews_4.55_x64__8wekyb3d8bbwe");
        let reglages = reglages();
        let plan = planifier(&reglages, &faux);
        assert_eq!(plan.len(), 1);
        assert!(plan[0].a_changer() && !plan[0].reglage.fiche().coche);
        plan[0].reglage.appliquer(&faux, RETIREE).unwrap();
        assert_eq!(faux.etat().paquets_retires.len(), 1);
        assert_eq!(plan[0].reglage.lire(&faux).unwrap().brut, RETIREE);
    }

    #[test]
    fn la_restauration_mene_au_store_et_le_dit() {
        let faux = Faux::default();
        let reglages = reglages();
        let news = reglages.iter().find(|r| r.fiche().id == "apps.news").unwrap();
        assert!(
            news.appliquer(&faux, INSTALLEE)
                .is_err_and(|e| e.contains("Microsoft Store"))
        );
        assert_eq!(faux.etat().store, ["Microsoft News"]);
        assert!(news.appliquer(&faux, "Remove-Item").is_err());
    }

    #[test]
    fn un_paquet_au_nom_voisin_n_est_pas_pris() {
        let faux = avec("Microsoft.BingNewsletter_1.0_x64__abc");
        assert!(installes(&faux, &["Microsoft.BingNews"]).is_empty());
    }
}
