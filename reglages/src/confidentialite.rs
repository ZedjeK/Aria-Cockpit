//! La vie privée : données envoyées à Microsoft, publicités et suggestions, services inutiles à ce matériel.

use aria_pc::profil::Profil;

use crate::applis::{Application, installes};
use crate::moteur::{Categorie, Cible, Fiche, Reglage, Valeur};
use crate::registre::{Dword, Groupe, Partie};
use crate::systeme::{Donnee, Issue, Ruche, Systeme};

fn fiche(id: &str, nom: &str) -> Fiche {
    Fiche::nouvelle(id, nom, Categorie::Confidentialite)
}

fn si(v: u32, voulu: u32, oui: &'static str, non: &'static str) -> String {
    if v == voulu { oui } else { non }.to_owned()
}

/// id, nom, ruche, clé, valeur, défaut, voulu, description, motif.
type Simple = (
    &'static str,
    &'static str,
    Ruche,
    &'static str,
    &'static str,
    Option<u32>,
    u32,
    fn(u32) -> String,
    &'static str,
);

const COLLECTE: &str = r"SOFTWARE\Policies\Microsoft\Windows\DataCollection";
const RECHERCHE: &str = r"SOFTWARE\Policies\Microsoft\Windows\Windows Search";
const AVANCES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const CONTENU_CLOUD: &str = r"Software\Policies\Microsoft\Windows\CloudContent";

/// « Suggestions et astuces de Windows » : des valeurs du compte, qui s'écrivent sans les droits.
pub(crate) const ID_SUGGESTIONS: &str = "privacy.suggestions";
/// La stratégie qui accompagnait ces suggestions jusqu'à la 0.31 : réglage à part, le seul des deux qui demande les
/// droits.
pub(crate) const ID_SUGGESTIONS_TIERS: &str = "privacy.thirdpartysuggestions";
pub(crate) const NOM_SUGGESTIONS_TIERS: &str = "Contenus d'autres éditeurs suggérés par Windows à la une";

const SIMPLES: [Simple; 17] = [
    (
        "privacy.telemetry",
        "Données de diagnostic envoyées à Microsoft",
        Ruche::Machine,
        COLLECTE,
        "AllowTelemetry",
        None,
        1,
        |v| match v {
            0 | 1 => "Obligatoires uniquement (minimum)".to_owned(),
            3 => "Facultatives (complètes)".to_owned(),
            _ => format!("Niveau {v}"),
        },
        "Le minimum autorisé par Windows 11 Pro : seules les données nécessaires à la sécurité et aux mises à jour. (Le niveau zéro est réservé aux éditions Entreprise et Éducation.)",
    ),
    (
        "privacy.feedback",
        "Demandes de commentaires de Windows",
        Ruche::Machine,
        COLLECTE,
        "DoNotShowFeedbackNotifications",
        Some(0),
        1,
        |v| si(v, 1, "Jamais", "Autorisées"),
        "Plus de fenêtres « Que pensez-vous de… ? » de Windows.",
    ),
    (
        "privacy.typingdata",
        "Envoi de ta frappe et de ton écriture manuscrite à Microsoft",
        Ruche::Machine,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\TextInput",
        "AllowLinguisticDataCollection",
        Some(1),
        0,
        |v| si(v, 0, "Refusé", "Autorisé"),
        "Windows n'envoie plus à Microsoft ce que tu tapes ou écris à la main pour améliorer sa reconnaissance et ses suggestions. La saisie et les suggestions continuent de fonctionner sur le PC.",
    ),
    (
        "privacy.tailored",
        "Expériences personnalisées (pubs et conseils selon tes données)",
        Ruche::Utilisateur,
        CONTENU_CLOUD,
        "DisableTailoredExperiencesWithDiagnosticData",
        Some(0),
        1,
        |v| si(v, 1, "Désactivées", "Activées"),
        "Microsoft n'utilise plus tes données de diagnostic pour te proposer des conseils, offres et publicités.",
    ),
    (
        ID_SUGGESTIONS_TIERS,
        NOM_SUGGESTIONS_TIERS,
        Ruche::Utilisateur,
        CONTENU_CLOUD,
        "DisableThirdPartySuggestions",
        Some(0),
        1,
        |v| si(v, 1, "Désactivés", "Autorisés"),
        "Windows à la une (écran de verrouillage, astuces, menu Démarrer) ne suggère plus d'applications ni de contenus d'autres éditeurs.",
    ),
    (
        "privacy.advertisingid",
        "Identifiant de publicité",
        Ruche::Machine,
        r"SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo",
        "DisabledByGroupPolicy",
        Some(0),
        1,
        |v| si(v, 1, "Désactivé", "Au choix des applications"),
        "Les applications ne peuvent plus te suivre d'une application à l'autre pour cibler leurs publicités.",
    ),
    (
        "privacy.activity",
        "Historique d'activité",
        Ruche::Machine,
        r"SOFTWARE\Policies\Microsoft\Windows\System",
        "EnableActivityFeed",
        Some(1),
        0,
        |v| si(v, 0, "Désactivé", "Activé"),
        "Windows ne garde plus l'historique des applications, fichiers et sites utilisés.",
    ),
    (
        "privacy.startwebsearch",
        "Recherche Bing dans le menu Démarrer",
        Ruche::Utilisateur,
        r"Software\Policies\Microsoft\Windows\Explorer",
        "DisableSearchBoxSuggestions",
        Some(0),
        1,
        |v| si(v, 1, "Désactivée", "Activée"),
        "La recherche du menu Démarrer reste sur le PC, sans résultats Bing. Effet secondaire : plus de recherches récentes dans la barre de recherche de l'Explorateur. Effet à la prochaine ouverture de session.",
    ),
    (
        "privacy.searchhighlights",
        "Mises en avant de la recherche (illustrations et contenus du jour)",
        Ruche::Machine,
        RECHERCHE,
        "EnableDynamicContentInWSB",
        Some(1),
        0,
        |v| si(v, 0, "Masquées", "Affichées"),
        "Plus d'illustration ni de contenu du jour proposé par Microsoft dans la recherche du menu Démarrer.",
    ),
    (
        "privacy.cloudsearch",
        "Recherche dans tes contenus en ligne (OneDrive, SharePoint…)",
        Ruche::Machine,
        RECHERCHE,
        "AllowCloudSearch",
        Some(1),
        0,
        |v| {
            match v {
                0 => "Désactivée",
                2 => "Au choix de l'utilisateur",
                _ => "Activée",
            }
            .to_owned()
        },
        "La recherche de Windows reste sur le PC : elle n'interroge plus tes contenus en ligne (OneDrive, SharePoint…). À laisser tel quel si tu retrouves tes fichiers en ligne par la recherche du menu Démarrer.",
    ),
    (
        "privacy.startrecommendations",
        "Recommandations du menu Démarrer (astuces, applications…)",
        Ruche::Utilisateur,
        AVANCES,
        "Start_IrisRecommendations",
        Some(1),
        0,
        |v| si(v, 0, "Masquées", "Affichées"),
        "Plus d'astuces ni d'applications mises en avant par Microsoft dans le menu Démarrer. Tes fichiers récents restent.",
    ),
    (
        "privacy.silentinstalls",
        "Installation automatique d'applications suggérées",
        Ruche::Utilisateur,
        CDM,
        "SilentInstalledAppsEnabled",
        Some(1),
        0,
        |v| si(v, 0, "Désactivée", "Activée"),
        "Windows n'installe plus de lui-même les applications que Microsoft met en avant : celles retirées dans « Applications » ne reviennent plus par ce biais. Une grosse mise à jour de Windows peut encore en réinstaller.",
    ),
    (
        "privacy.applaunch",
        "Suivi des applications lancées",
        Ruche::Utilisateur,
        AVANCES,
        "Start_TrackProgs",
        Some(1),
        0,
        |v| si(v, 0, "Désactivé", "Activé"),
        "Windows ne note plus les applications que tu lances. La liste « Les plus utilisées » du menu Démarrer disparaît.",
    ),
    (
        "privacy.languagelist",
        "Accès des sites web à ta liste de langues",
        Ruche::Utilisateur,
        r"Control Panel\International\User Profile",
        "HttpAcceptLanguageOptOut",
        Some(0),
        1,
        |v| si(v, 1, "Refusé", "Autorisé"),
        "Les sites ne reçoivent plus la liste de tes langues installées, une information qui aide à t'identifier.",
    ),
    (
        "privacy.remoteassistance",
        "Assistance à distance (invitation à prendre la main sur ce PC)",
        Ruche::Machine,
        r"SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services",
        "fAllowToGetHelp",
        None,
        0,
        |v| si(v, 0, "Interdite", "Autorisée"),
        "Plus d'invitation d'Assistance à distance (fichier ou e-mail) permettant à quelqu'un de voir ou de piloter ce PC. Tant que ce réglage est en place, la case correspondante des Propriétés système ne se change plus à la main.",
    ),
    (
        "privacy.deliveryoptimization",
        "Échange de mises à jour avec d'autres PC (Optimisation de la distribution)",
        Ruche::Machine,
        r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization",
        "DODownloadMode",
        None,
        0,
        |v| match v {
            0 => "Aucun échange (serveurs seulement)".to_owned(),
            1 => "Avec les PC du réseau local".to_owned(),
            2 => "Avec les PC d'un groupe".to_owned(),
            3 => "Avec les PC du réseau local et d'Internet".to_owned(),
            99 => "Mode simple (sans le service en ligne)".to_owned(),
            100 => "Contournement (BITS)".to_owned(),
            _ => format!("Mode {v}"),
        },
        "Windows ne récupère plus de morceaux de mises à jour auprès d'autres PC et ne leur en envoie plus : tout vient des serveurs. Par défaut, cet échange se limite aux PC de ton réseau local.",
    ),
    (
        "privacy.recall",
        "Recall (captures d'écran analysées par l'IA)",
        Ruche::Machine,
        r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
        "DisableAIDataAnalysis",
        None,
        1,
        |v| si(v, 1, "Captures désactivées", "Captures autorisées"),
        "Windows n'enregistre plus de captures de ton écran. Attention : les captures déjà enregistrées sont supprimées, définitivement. Restaurer ce réglage autorise de nouveau Recall, sans rendre les anciennes captures.",
    ),
];

const SUGGESTIONS: &[Partie] = &[
    (CDM, "SubscribedContent-338393Enabled", 1, 0),
    (CDM, "SubscribedContent-353694Enabled", 1, 0),
    (CDM, "SubscribedContent-353696Enabled", 1, 0),
    (CDM, "SubscribedContent-338389Enabled", 1, 0),
    (CDM, "SubscribedContent-338387Enabled", 1, 0),
    (CDM, "RotatingLockScreenOverlayEnabled", 1, 0),
    (CDM, "SystemPaneSuggestionsEnabled", 1, 0),
];
const CONFIGURATION: &[Partie] = &[
    (CDM, "SubscribedContent-310093Enabled", 1, 0),
    (
        r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
        "ScoobeSystemSettingEnabled",
        1,
        0,
    ),
];
const COMPTE: &[Partie] = &[
    (AVANCES, "Start_AccountNotifications", 1, 0),
    (AVANCES, "ShowSyncProviderNotifications", 1, 0),
];

const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";

/// Un service Windows qu'on passe en « désactivé ».
struct Service {
    fiche: Fiche,
    service: &'static str,
    motif: &'static str,
    sans_objet: Option<String>,
    /// Applications dont la présence rend le service nécessaire.
    requis_par: &'static [&'static str],
}

fn mode(brut: &str) -> Option<(&'static str, &'static str)> {
    // (argument de sc.exe, texte affiché)
    match brut {
        "auto" => Some(("auto", "Automatique")),
        "delayed" => Some(("delayed-auto", "Automatique (différé)")),
        "manual" => Some(("demand", "Manuel")),
        "disabled" => Some(("disabled", "Désactivé")),
        _ => None,
    }
}

fn valeur_de(brut: &str) -> Valeur {
    Valeur::nouvelle(brut, mode(brut).map_or(brut, |(_, texte)| texte))
}

impl Service {
    fn cle(&self) -> String {
        format!(r"{SERVICES}\{}", self.service)
    }

    fn mot(&self, systeme: &dyn Systeme, nom: &str) -> Option<u32> {
        match systeme.lire(Ruche::Machine, &self.cle(), nom) {
            Some(Donnee::Mot(v)) => Some(v),
            _ => None,
        }
    }
}

impl Reglage for Service {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        if self.mot(systeme, "Start").is_none() {
            return Some("Service absent de ce Windows".to_owned());
        }
        if !self.requis_par.is_empty() && !installes(systeme, self.requis_par).is_empty() {
            return Some("Application Xbox installée : nécessaire au Game Pass".to_owned());
        }
        self.sans_objet.clone()
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        let demarrage = self.mot(systeme, "Start").ok_or("Service introuvable.")?;
        let differe = self.mot(systeme, "DelayedAutostart") == Some(1);
        Ok(valeur_de(match demarrage {
            2 if differe => "delayed",
            2 => "auto",
            4 => "disabled",
            // 3, et 0 ou 1 réservés aux pilotes.
            _ => "manual",
        }))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: valeur_de("disabled"),
            motif: self.motif.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        mode(brut).map(|(_, texte)| texte.to_owned())
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let (argument, _) = mode(brut).ok_or_else(|| format!("Mode de démarrage inconnu : {brut}"))?;
        systeme.commande_service(&["config", self.service, "start=", argument])?;
        // Effet immédiat, sans gravité s'il échoue : le mode de démarrage, lui, est réglé.
        if brut == "disabled" {
            let _ = systeme.commande_service(&["stop", self.service]);
        } else if brut != "manual" {
            let _ = systeme.commande_service(&["start", self.service]);
        }
        Ok(())
    }
}

fn service(
    service: &'static str,
    nom: &str,
    coche: bool,
    motif: &'static str,
    sans_objet: Option<String>,
) -> Service {
    let mut fiche = fiche(&format!("service.{service}"), nom).avec_les_droits();
    fiche.coche = coche;
    Service {
        fiche,
        service,
        motif,
        sans_objet,
        requis_par: &[],
    }
}

/// Le spouleur ne se coupe que si l'on sait qu'aucune imprimante réelle n'est installée.
fn raison_d_imprimante(imprimantes: Option<&[String]>) -> Option<String> {
    match imprimantes {
        None => Some("Imprimantes illisibles : laissé tel quel par prudence".to_owned()),
        Some([]) => None,
        Some(noms) => Some(format!("Imprimante installée : {}", noms.join(", "))),
    }
}

/// Les réglages de l'onglet Confidentialité.
pub(crate) fn reglages(profil: &Profil, systeme: &dyn Systeme) -> Vec<Box<dyn Reglage>> {
    let mut tous: Vec<Box<dyn Reglage>> = Vec::new();
    for (id, nom, ruche, cle, valeur, defaut, voulu, decrire, motif) in SIMPLES {
        let recall = id == "privacy.recall";
        let mut fiche = fiche(id, nom);
        fiche.redemarrage = id == "privacy.startwebsearch";
        fiche.coche = id != "privacy.deliveryoptimization";
        fiche.cache_si_sans_objet = recall;
        // La ruche de la machine, et les stratégies, même celles du compte, ne s'écrivent qu'avec les droits.
        fiche.droits = ruche == Ruche::Machine || cle.contains(r"\Policies\");
        tous.push(Box::new(Dword {
            fiche,
            ruche,
            cle,
            nom: valeur,
            defaut,
            voulu,
            motif,
            decrire,
            sans_objet: (recall && !systeme.recall_present())
                .then(|| "Recall absent (PC Copilot+ uniquement)".to_owned()),
        }));
    }
    let groupe = |id: &str, nom: &str, parties: &'static [Partie], motif, coupe, actif| {
        let mut fiche = fiche(id, nom);
        fiche.droits = parties.iter().any(|(cle, ..)| cle.contains(r"\Policies\"));
        Box::new(Groupe {
            fiche,
            parties,
            motif,
            coupe,
            actif,
        }) as Box<dyn Reglage>
    };
    tous.push(groupe(
        ID_SUGGESTIONS,
        "Suggestions et astuces de Windows (Paramètres, écran de verrouillage)",
        SUGGESTIONS,
        "Plus de contenus « suggérés » ni de publicités dans les Paramètres, les notifications et l'écran de verrouillage.",
        "Désactivées",
        "Activées",
    ));
    tous.push(groupe(
        "privacy.setupprompts",
        "Écrans « Terminons la configuration » et de bienvenue",
        CONFIGURATION,
        "Windows ne propose plus, en plein écran après une mise à jour, de « terminer la configuration » (compte Microsoft, OneDrive, Microsoft 365…) ni son écran de bienvenue.",
        "Désactivés",
        "Activés",
    ));
    tous.push(groupe(
        "privacy.accountreminders",
        "Rappels de compte Microsoft (menu Démarrer) et bandeaux OneDrive (Explorateur)",
        COMPTE,
        "Plus de rappels sur ton compte Microsoft dans le menu Démarrer (stockage cloud, abonnements) ni de bandeaux du fournisseur de synchronisation dans l'Explorateur, publicités comme messages d'information. La synchronisation continue.",
        "Désactivés",
        "Activés",
    ));
    let mut copilot = fiche("privacy.copilot", "Application Copilot");
    copilot.coche = false;
    tous.push(Box::new(Application {
        fiche: copilot,
        paquets: &["Microsoft.Copilot"],
        description: "Désinstalle l'application Copilot pour ton compte. Réinstallable à tout moment depuis le Microsoft Store.",
        recherche: "Microsoft Copilot",
    }));
    tous.push(Box::new(service(
        "DiagTrack",
        "Service de télémétrie (Expériences utilisateur connectées)",
        true,
        "Envoie les données de diagnostic à Microsoft. Le couper n'a aucun effet sur le fonctionnement de Windows.",
        None,
    )));
    tous.push(Box::new(service(
        "Spooler",
        "Spouleur d'impression",
        true,
        "Aucune imprimante réelle installée : le spouleur reste une porte d'entrée connue pour des attaques (failles « PrintNightmare »). Attention : « Imprimer en PDF » ne fonctionnera plus. À réactiver depuis Restauration si tu branches une imprimante.",
        raison_d_imprimante(profil.peripheriques.imprimantes.as_deref()),
    )));
    tous.push(Box::new(service(
        "Fax",
        "Service de télécopie (Fax)",
        true,
        "Envoi et réception de fax par modem : inutile sans ligne de fax.",
        None,
    )));
    for (nom, libelle) in [
        ("XblAuthManager", "Service Xbox : authentification Xbox Live"),
        ("XblGameSave", "Service Xbox : sauvegardes de jeu dans le cloud"),
        ("XboxNetApiSvc", "Service Xbox : réseau Xbox Live"),
    ] {
        let mut xbox = service(
            nom,
            libelle,
            false,
            "Ni l'application Xbox ni Game Pass ne sont installés. Attention : certains jeux Steam liés à un compte Xbox (Forza, Halo…) en ont besoin.",
            None,
        );
        xbox.requis_par = &["Microsoft.GamingApp", "Microsoft.XboxApp"];
        tous.push(Box::new(xbox));
    }
    tous.push(Box::new(service(
        "lfsvc",
        "Service de géolocalisation",
        false,
        "Position du PC pour les applications. Sur un PC fixe, sert surtout au fuseau horaire automatique et à la météo locale.",
        profil
            .portable()
            .then(|| "Portable : la position sert à Localiser mon appareil".to_owned()),
    )));
    tous
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faux::Faux;
    use crate::moteur::planifier;

    fn faux_avec_services() -> Faux {
        let faux = Faux::default();
        for nom in ["DiagTrack", "Spooler", "XblGameSave"] {
            let cle = format!(r"{SERVICES}\{nom}");
            faux.poser(Ruche::Machine, &cle, "Start", Donnee::Mot(2));
        }
        faux
    }

    fn profil() -> Profil {
        let mut profil = Profil::default();
        profil.peripheriques.imprimantes = Some(Vec::new());
        profil
    }

    #[test]
    fn chaque_reglage_a_un_identifiant_unique_et_recall_se_cache() {
        let faux = faux_avec_services();
        let reglages = reglages(&profil(), &faux);
        let mut ids: Vec<&str> = reglages.iter().map(|r| r.fiche().id.as_str()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total);
        let plan = planifier(&reglages, &faux);
        assert!(!plan.iter().any(|l| l.reglage.fiche().id == "privacy.recall"));
        faux.etat().recall = true;
        let reglages = super::reglages(&profil(), &faux);
        assert!(
            planifier(&reglages, &faux)
                .iter()
                .any(|l| l.reglage.fiche().id == "privacy.recall")
        );
    }

    #[test]
    fn les_suggestions_du_compte_se_passent_des_droits_et_seule_leur_strategie_les_demande() {
        let faux = faux_avec_services();
        let reglages = reglages(&profil(), &faux);
        let droits = |id: &str| {
            reglages
                .iter()
                .find(|r| r.fiche().id == id)
                .map(|r| r.fiche().droits)
        };
        assert_eq!(droits(ID_SUGGESTIONS), Some(false));
        assert_eq!(droits(ID_SUGGESTIONS_TIERS), Some(true));
        let groupe = reglages.iter().find(|r| r.fiche().id == ID_SUGGESTIONS).unwrap();
        assert_eq!(
            groupe.lire(&faux).unwrap().brut.split(';').count(),
            SUGGESTIONS.len()
        );
        assert!(SUGGESTIONS.iter().all(|(cle, ..)| !cle.contains(r"\Policies\")));
    }

    #[test]
    fn un_service_se_desactive_puis_revient_dans_son_mode() {
        let faux = faux_avec_services();
        let reglages = reglages(&profil(), &faux);
        let spouleur = reglages
            .iter()
            .find(|r| r.fiche().id == "service.Spooler")
            .unwrap();
        assert_eq!(spouleur.lire(&faux).unwrap().brut, "auto");
        spouleur.appliquer(&faux, "disabled").unwrap();
        assert_eq!(spouleur.lire(&faux).unwrap().affiche, "Désactivé");
        spouleur.appliquer(&faux, "delayed").unwrap();
        assert_eq!(spouleur.lire(&faux).unwrap().brut, "delayed");
        assert_eq!(
            faux.etat().services,
            [
                "config Spooler start= disabled",
                "stop Spooler",
                "config Spooler start= delayed-auto",
                "start Spooler"
            ]
        );
        assert!(spouleur.appliquer(&faux, "auto binPath= calc.exe").is_err());
    }

    #[test]
    fn le_spouleur_reste_si_une_imprimante_est_la_ou_si_on_ne_sait_pas() {
        assert!(raison_d_imprimante(None).is_some());
        assert!(raison_d_imprimante(Some(&[])).is_none());
        assert!(raison_d_imprimante(Some(&["Brother".to_owned()])).is_some_and(|r| r.contains("Brother")));
    }

    #[test]
    fn chaque_cible_se_relit_et_chaque_valeur_d_avant_est_recevable() {
        let faux = faux_avec_services();
        let reglages = reglages(&profil(), &faux);
        for ligne in planifier(&reglages, &faux).iter().filter(|l| l.a_changer()) {
            let reglage = ligne.reglage;
            let id = &reglage.fiche().id;
            let avant = &ligne.actuelle.as_ref().unwrap().brut;
            let cible = &ligne.cible.as_ref().unwrap().valeur.brut;
            assert!(reglage.decrire(avant).is_some(), "{id} : {avant}");
            reglage.appliquer(&faux, cible).unwrap();
            assert!(reglage.atteint(&reglage.lire(&faux).unwrap().brut, cible), "{id}");
        }
    }
}
