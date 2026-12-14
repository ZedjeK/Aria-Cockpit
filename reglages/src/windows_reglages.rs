//! Les réglages Windows : écrans, alimentation, jeu, souris, veille prolongée, pilotes de Windows Update.

use aria_pc::profil::{Ecran, Profil};

use crate::moteur::{Cible, Fiche, Reglage, Valeur};
use crate::registre::{Dword, OptionDirectx, fiche_windows};
use crate::systeme::{Donnee, Issue, Ruche, Systeme};

// Les plans et les modes d'alimentation de Windows.
const EQUILIBRE: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const PERFORMANCES: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const ECONOMIE: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
const OPTIMALES: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const MODE_PERFORMANCES: &str = "ded574b5-45a0-4f42-8737-46345c09c238";
const MODE_EQUILIBRE: &str = "00000000-0000-0000-0000-000000000000";
const MODE_EFFICACITE: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";
const MODE_BATTERIE: &str = "3af9b8d9-7c97-431d-ad78-34a8bfea439f";
/// État minimal du processeur recommandé en Performances élevées.
const ETAT_MINIMAL: u32 = 20;

/// Un identifiant au format `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
fn guid(brut: &str) -> bool {
    brut.len() == 36
        && brut.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

fn nom_du_plan(plan: &str) -> &'static str {
    match plan {
        EQUILIBRE => "Équilibré",
        PERFORMANCES => "Performances élevées",
        ECONOMIE => "Économie d'énergie",
        OPTIMALES => "Performances optimales (plan)",
        _ => "Personnalisé",
    }
}

fn nom_du_mode(mode: &str) -> &'static str {
    match mode {
        MODE_PERFORMANCES => "Performances optimales",
        MODE_EQUILIBRE => "Équilibré",
        MODE_EFFICACITE => "Efficacité énergétique optimale",
        MODE_BATTERIE => "Économiseur de batterie",
        _ => "Autre",
    }
}

fn plan(p: &str) -> Valeur {
    Valeur::nouvelle(p, nom_du_plan(p))
}

struct Frequence {
    fiche: Fiche,
    sortie: String,
    maximum: u32,
    motif: String,
}

impl Frequence {
    fn nouvelle(ecran: &Ecran) -> Self {
        Self {
            fiche: fiche_windows(
                &format!("windows.refresh.{}", ecran.sortie),
                &format!("Fréquence : {}", ecran.nom),
            ),
            sortie: ecran.sortie.clone(),
            maximum: ecran.frequence_max,
            motif: format!(
                "Fréquence maximale de l'écran à {}x{} : plus fluide et moins de latence.",
                ecran.largeur, ecran.hauteur
            ),
        }
    }
}

fn hertz(v: u32) -> Valeur {
    Valeur::nouvelle(v.to_string(), format!("{v} Hz"))
}

impl Reglage for Frequence {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        (self.maximum == 0).then(|| "Fréquences de l'écran illisibles".to_owned())
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        systeme.frequence(&self.sortie).map(hertz)
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: hertz(self.maximum),
            motif: self.motif.clone(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        let v: u32 = brut.parse().ok().filter(|v| (20..=1000).contains(v))?;
        Some(hertz(v).affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let v = brut.parse().map_err(|_| format!("Valeur inattendue : {brut}"))?;
        systeme.regler_frequence(&self.sortie, v)
    }
}

struct PlanAlimentation {
    fiche: Fiche,
    portable: bool,
}

impl Reglage for PlanAlimentation {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        (!self.portable && !systeme.plan_existe(PERFORMANCES))
            .then(|| "Plan Performances élevées absent de ce PC (Windows en veille moderne)".to_owned())
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(plan(&systeme.plan_actif()?))
    }

    fn cible(&self, systeme: &dyn Systeme) -> Issue<Cible> {
        let actuel = systeme.plan_actif()?;
        let (voulu, motif) = if !self.portable {
            if actuel == OPTIMALES {
                (
                    actuel.as_str(),
                    "Plan Performances optimales conservé : il est encore plus agressif que Performances élevées.",
                )
            } else {
                (
                    PERFORMANCES,
                    "Processeur toujours prêt à répondre. L'état minimal réduit (réglage suivant) lui permet quand même de ralentir au repos.",
                )
            }
        } else if actuel == ECONOMIE {
            (
                EQUILIBRE,
                "Le plan Économie d'énergie bride le processeur. Équilibré est très réactif sur les processeurs récents.",
            )
        } else {
            (
                actuel.as_str(),
                "Portable : plan conservé pour préserver la batterie et limiter la chauffe.",
            )
        };
        Ok(Cible {
            valeur: plan(voulu),
            motif: motif.to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        guid(brut).then(|| nom_du_plan(brut).to_owned())
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        systeme.activer_plan(brut)
    }
}

struct EtatMinimal {
    fiche: Fiche,
    portable: bool,
}

fn pourcent(v: u32) -> Valeur {
    Valeur::nouvelle(v.to_string(), format!("{v} %"))
}

impl Reglage for EtatMinimal {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        if self.portable {
            Some("PC portable : le plan Performances élevées n'est pas utilisé".to_owned())
        } else if !systeme.plan_existe(PERFORMANCES) {
            Some("Plan Performances élevées absent de ce PC".to_owned())
        } else {
            None
        }
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(pourcent(systeme.etat_minimal(PERFORMANCES)?))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: pourcent(ETAT_MINIMAL),
            motif: "Le processeur peut baisser sa fréquence au repos (moins de chaleur et de consommation) sans perdre en réactivité.".to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        let v: u32 = brut.parse().ok().filter(|v| *v <= 100)?;
        Some(pourcent(v).affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let v = brut.parse().map_err(|_| format!("Valeur inattendue : {brut}"))?;
        systeme.regler_etat_minimal(PERFORMANCES, v)
    }
}

struct ModeAlimentation {
    fiche: Fiche,
    portable: bool,
}

fn mode(m: &str) -> Valeur {
    Valeur::nouvelle(m, nom_du_mode(m))
}

impl Reglage for ModeAlimentation {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, systeme: &dyn Systeme) -> Option<String> {
        if !self.portable {
            return Some("PC fixe : remplacé par le plan Performances élevées".to_owned());
        }
        let actif = systeme.plan_actif().unwrap_or_default();
        if actif != EQUILIBRE && actif != ECONOMIE {
            return Some(format!(
                "Plan « {} » : ce mode ne s'applique qu'au plan Équilibré",
                nom_du_plan(&actif)
            ));
        }
        // Le mode se règle pour la source d'alimentation en cours : jamais celui sur batterie.
        (!systeme.sur_secteur())
            .then(|| "Portable sur batterie : le brancher sur secteur puis relancer Aria".to_owned())
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(mode(&systeme.mode_alimentation()?))
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: mode(MODE_PERFORMANCES),
            motif: "Le processeur réagit plus vite à chaque sollicitation, en jeu comme au bureau."
                .to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        guid(brut).then(|| nom_du_mode(brut).to_owned())
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        if systeme.plan_actif()? != EQUILIBRE {
            return Err("Le plan actif n'est pas Équilibré (changement de plan non retenu ?).".to_owned());
        }
        systeme.regler_mode_alimentation(brut)
    }
}

const ALIMENTATION: &str = r"SYSTEM\CurrentControlSet\Control\Power";

struct Hibernation {
    fiche: Fiche,
    portable: bool,
}

fn marche(active: bool) -> Valeur {
    if active {
        Valeur::nouvelle("on", "Activés")
    } else {
        Valeur::nouvelle("off", "Désactivés")
    }
}

impl Reglage for Hibernation {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn sans_objet(&self, _: &dyn Systeme) -> Option<String> {
        self.portable.then(|| {
            "Portable : la veille prolongée sauve le travail en cours quand la batterie se vide".to_owned()
        })
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        Ok(marche(
            match systeme.lire(Ruche::Machine, ALIMENTATION, "HibernateEnabled") {
                Some(Donnee::Mot(v)) => v != 0,
                _ => systeme.fichier_hibernation().is_some(),
            },
        ))
    }

    fn cible(&self, systeme: &dyn Systeme) -> Issue<Cible> {
        let libere = systeme.fichier_hibernation().filter(|o| *o > 0).map_or_else(
            || "Libère le fichier hiberfil.sys du disque système. ".to_owned(),
            |octets| {
                let go = format!("{:.1}", octets as f64 / f64::from(1_u32 << 30)).replace('.', ",");
                format!("Libère {go} Go sur le disque système (fichier hiberfil.sys). ")
            },
        );
        Ok(Cible {
            valeur: marche(false),
            motif: format!(
                "{libere}Le démarrage rapide, qui s'appuie sur la veille prolongée, est coupé avec elle : « Arrêter » éteint alors vraiment Windows, et le PC démarre à froid, quelques secondes de plus. La veille simple reste disponible. Restaurer ce réglage réactive la veille prolongée et recrée le fichier."
            ),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        matches!(brut, "on" | "off").then(|| marche(brut == "on").affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        if self.decrire(brut).is_none() {
            return Err(format!("Valeur inattendue : {brut}"));
        }
        systeme.regler_hibernation(brut == "on")
    }
}

struct Souris {
    fiche: Fiche,
}

/// « 6,10,1 » : les deux seuils, puis l'accélération.
fn lire_souris(brut: &str) -> Option<[i32; 3]> {
    let mut morceaux = brut.split(',').map(|m| m.parse::<i32>().ok());
    let valeurs = [morceaux.next()??, morceaux.next()??, morceaux.next()??];
    (morceaux.next().is_none() && valeurs.iter().all(|v| (0..=100).contains(v))).then_some(valeurs)
}

fn souris(v: [i32; 3]) -> Valeur {
    let [a, b, c] = v;
    Valeur::nouvelle(
        format!("{a},{b},{c}"),
        if c != 0 { "Activée" } else { "Désactivée" },
    )
}

impl Reglage for Souris {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        systeme.souris().map(souris)
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: souris([0, 0, 0]),
            motif: "Le curseur se déplace toujours de la même distance pour un même geste : visée plus régulière.".to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        lire_souris(brut).map(|v| souris(v).affiche)
    }

    /// Seule compte l'accélération, pas les seuils.
    fn atteint(&self, actuelle: &str, cible: &str) -> bool {
        let acceleree = |b: &str| lire_souris(b).is_some_and(|[_, _, a]| a != 0);
        acceleree(actuelle) == acceleree(cible)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        let v = lire_souris(brut).ok_or_else(|| format!("Valeur inattendue : {brut}"))?;
        systeme.regler_souris(v)
    }
}

struct Animations {
    fiche: Fiche,
}

fn animations(actives: bool) -> Valeur {
    if actives {
        Valeur::nouvelle("1", "Activées")
    } else {
        Valeur::nouvelle("0", "Désactivées")
    }
}

impl Reglage for Animations {
    fn fiche(&self) -> &Fiche {
        &self.fiche
    }

    fn lire(&self, systeme: &dyn Systeme) -> Issue<Valeur> {
        systeme.animations().map(animations)
    }

    fn cible(&self, _: &dyn Systeme) -> Issue<Cible> {
        Ok(Cible {
            valeur: animations(false),
            motif: "Option de confort : interface plus vive à l'œil, sans gain réel en jeu.".to_owned(),
        })
    }

    fn decrire(&self, brut: &str) -> Option<String> {
        matches!(brut, "0" | "1").then(|| animations(brut == "1").affiche)
    }

    fn appliquer(&self, systeme: &dyn Systeme, brut: &str) -> Issue {
        if self.decrire(brut).is_none() {
            return Err(format!("Valeur inattendue : {brut}"));
        }
        systeme.regler_animations(brut == "1")
    }
}

fn non_coche(mut fiche: Fiche) -> Fiche {
    fiche.coche = false;
    fiche
}

fn au_redemarrage(mut fiche: Fiche) -> Fiche {
    fiche.redemarrage = true;
    fiche
}

/// Les réglages de l'onglet Windows, dans l'ordre de la page.
pub(crate) fn reglages(profil: &Profil) -> Vec<Box<dyn Reglage>> {
    let portable = profil.portable();
    let mut tous: Vec<Box<dyn Reglage>> = profil
        .ecrans
        .iter()
        .map(|e| Box::new(Frequence::nouvelle(e)) as Box<dyn Reglage>)
        .collect();
    tous.push(Box::new(PlanAlimentation {
        fiche: fiche_windows("windows.powerplan", "Plan d'alimentation").avec_les_droits(),
        portable,
    }));
    tous.push(Box::new(EtatMinimal {
        fiche: fiche_windows(
            "windows.cpuminstate",
            "État minimal du processeur (Performances élevées)",
        )
        .avec_les_droits(),
        portable,
    }));
    tous.push(Box::new(ModeAlimentation {
        fiche: fiche_windows("windows.powermode", "Mode d'alimentation (sur secteur)").avec_les_droits(),
        portable,
    }));
    tous.push(Box::new(Hibernation {
        fiche: non_coche(fiche_windows(
            "windows.hibernation",
            "Veille prolongée et démarrage rapide",
        ))
        .avec_les_droits(),
        portable,
    }));
    tous.push(Box::new(Dword {
        fiche: fiche_windows("windows.gamemode", "Mode Jeu"),
        ruche: Ruche::Utilisateur,
        cle: r"Software\Microsoft\GameBar",
        nom: "AutoGameModeEnabled",
        defaut: Some(1),
        voulu: 1,
        motif: "Donne la priorité au jeu et suspend les mises à jour Windows pendant les parties.",
        decrire: |v| if v == 1 { "Activé" } else { "Désactivé" }.to_owned(),
        sans_objet: None,
    }));
    tous.push(Box::new(Dword {
        fiche: au_redemarrage(fiche_windows("windows.hags", "Planification GPU accélérée")).avec_les_droits(),
        ruche: Ruche::Machine,
        cle: r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        nom: "HwSchMode",
        defaut: None,
        voulu: 2,
        motif: "Réduit la latence et est indispensable à la génération d'images DLSS (Frame Generation).",
        decrire: |v| if v == 2 { "Activée" } else { "Désactivée" }.to_owned(),
        sans_objet: profil
            .carte_nvidia()
            .is_none()
            .then(|| "Réservé aux cartes NVIDIA dans Aria".to_owned()),
    }));
    tous.push(Box::new(OptionDirectx {
        fiche: fiche_windows(
            "windows.windowedoptimizations",
            "Optimisations des jeux en mode fenêtré",
        ),
        option: "SwapEffectUpgradeEnable",
        motif: "Réduit la latence des jeux DirectX 10/11 en fenêtré et sans bordure, et y permet le VRR.",
    }));
    tous.push(Box::new(OptionDirectx {
        fiche: fiche_windows("windows.vrr", "Taux de rafraîchissement variable (VRR)"),
        option: "VRROptimizeEnable",
        motif: "Étend G-Sync / FreeSync aux jeux qui ne le gèrent pas nativement. Sans effet si l'écran n'est pas compatible.",
    }));
    tous.push(Box::new(Dword {
        fiche: fiche_windows("windows.backgroundrecording", "Enregistrement en arrière-plan (Xbox Game Bar)"),
        ruche: Ruche::Utilisateur,
        cle: r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
        nom: "HistoricalCaptureEnabled",
        defaut: Some(0),
        voulu: 0,
        motif: "Enregistre la partie en continu : coûte des performances. Les captures manuelles restent possibles.",
        decrire: |v| if v == 1 { "Activé" } else { "Désactivé" }.to_owned(),
        sans_objet: None,
    }));
    tous.push(Box::new(Souris {
        fiche: fiche_windows("windows.mouseacceleration", "Accélération de la souris"),
    }));
    tous.push(Box::new(Animations {
        fiche: non_coche(fiche_windows("windows.animations", "Animations de Windows")),
    }));
    tous.push(Box::new(Dword {
        fiche: non_coche(fiche_windows("windows.wudrivers", "Pilotes livrés par Windows Update")).avec_les_droits(),
        ruche: Ruche::Machine,
        cle: r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
        nom: "ExcludeWUDriversInQualityUpdate",
        defaut: Some(0),
        voulu: 1,
        motif: "Windows Update ne remplace plus tes pilotes de lui-même, dont celui de la carte graphique : un pilote changé sans toi peut défaire un réglage GPU validé. Contrepartie : les autres pilotes (réseau, audio, chipset…) ne sont plus mis à jour par Windows Update non plus, c'est à toi de les suivre.",
        decrire: |v| if v == 1 { "Exclus" } else { "Inclus" }.to_owned(),
        sans_objet: None,
    }));
    tous
}

#[cfg(test)]
mod tests {
    use aria_pc::profil::GenreMachine;

    use super::*;
    use crate::faux::Faux;
    use crate::moteur::planifier;

    fn tour() -> Profil {
        Profil {
            ecrans: vec![Ecran {
                sortie: r"\\.\DISPLAY1".to_owned(),
                nom: "MSI".to_owned(),
                largeur: 3440,
                hauteur: 1440,
                frequence_max: 144,
                ..Ecran::default()
            }],
            ..Profil::default()
        }
    }

    fn faux() -> Faux {
        let faux = Faux::default();
        {
            let mut etat = faux.etat();
            etat.plan = EQUILIBRE.to_owned();
            etat.mode = MODE_EQUILIBRE.to_owned();
            etat.souris = [6, 10, 1];
            etat.animations = true;
            etat.etat_minimal = 100;
            etat.hibernation = Some(12 << 30);
            etat.frequences.insert(r"\\.\DISPLAY1".to_owned(), 60);
        }
        faux
    }

    fn ligne_de<'a>(plan: &'a [crate::moteur::Ligne<'_>], id: &str) -> &'a crate::moteur::Ligne<'a>
    where
        'a: 'a,
    {
        plan.iter().find(|l| l.reglage.fiche().id == id).unwrap()
    }

    #[test]
    fn une_tour_recoit_les_cibles_du_fixe() {
        let (reglages, faux) = (reglages(&tour()), faux());
        let plan = planifier(&reglages, &faux);
        let cible = |id| ligne_de(&plan, id).cible.as_ref().unwrap().valeur.affiche.clone();
        assert_eq!(cible(r"windows.refresh.\\.\DISPLAY1"), "144 Hz");
        assert_eq!(cible("windows.powerplan"), "Performances élevées");
        assert_eq!(cible("windows.cpuminstate"), "20 %");
        assert!(ligne_de(&plan, "windows.powermode").sans_objet.is_some());
        assert!(ligne_de(&plan, "windows.hags").sans_objet.is_some());
        assert!(ligne_de(&plan, "windows.hibernation").a_changer());
        assert!(!ligne_de(&plan, "windows.hibernation").reglage.fiche().coche);
        assert!(!ligne_de(&plan, "windows.gamemode").a_changer());
        assert!(ligne_de(&plan, "windows.mouseacceleration").a_changer());
    }

    #[test]
    fn un_portable_garde_son_plan_et_regle_le_mode_sur_secteur() {
        let mut profil = tour();
        profil.machine.genre = GenreMachine::Portable;
        let (reglages, faux) = (reglages(&profil), faux());
        let plan = planifier(&reglages, &faux);
        assert!(!ligne_de(&plan, "windows.powerplan").a_changer());
        assert!(ligne_de(&plan, "windows.powermode").a_changer());
        assert!(ligne_de(&plan, "windows.hibernation").sans_objet.is_some());
        faux.etat().sur_batterie = true;
        let plan = planifier(&reglages, &faux);
        assert!(ligne_de(&plan, "windows.powermode").sans_objet.is_some());
        faux.etat().plan = ECONOMIE.to_owned();
        let plan = planifier(&reglages, &faux);
        let cible = ligne_de(&plan, "windows.powerplan").cible.as_ref().unwrap();
        assert_eq!(cible.valeur.brut, EQUILIBRE);
    }

    #[test]
    fn chaque_cible_s_applique_et_se_relit_et_chaque_valeur_d_avant_est_recevable() {
        let mut profil = tour();
        for portable in [false, true] {
            if portable {
                profil.machine.genre = GenreMachine::Portable;
            }
            let (reglages, faux) = (reglages(&profil), faux());
            for ligne in planifier(&reglages, &faux).iter().filter(|l| l.a_changer()) {
                let (reglage, actuelle) = (ligne.reglage, ligne.actuelle.as_ref().unwrap());
                let cible = &ligne.cible.as_ref().unwrap().valeur.brut;
                let id = &reglage.fiche().id;
                assert!(
                    reglage.decrire(&actuelle.brut).is_some(),
                    "{id} : {}",
                    actuelle.brut
                );
                assert!(reglage.decrire(cible).is_some(), "{id} : {cible}");
                reglage.appliquer(&faux, cible).unwrap();
                assert!(reglage.atteint(&reglage.lire(&faux).unwrap().brut, cible), "{id}");
                reglage.appliquer(&faux, &actuelle.brut).unwrap();
            }
        }
    }

    #[test]
    fn les_valeurs_irrecevables_sont_refusees() {
        let reglages = reglages(&tour());
        for reglage in &reglages {
            for faux in ["", "calc.exe", "1;1", "-5", "999999999999"] {
                assert!(reglage.decrire(faux).is_none(), "{} : {faux}", reglage.fiche().id);
            }
        }
    }
}
