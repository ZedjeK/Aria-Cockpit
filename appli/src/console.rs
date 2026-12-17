//! La version console d'Aria Cockpit : `Aria-Cockpit.exe --console`, dans le même exe que la fenêtre (rien de plus à
//! livrer). Pour modifier le PC, elle se relance avec les droits administrateur, après l'accord de Windows. Elle fait
//! le même parcours que la page Optimisation, avec les mêmes réglages, la même sauvegarde et le même point de
//! restauration, sans fenêtre : diagnostic, état des réglages, choix par numéros, confirmation, application, rapport.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use aria_pc::diagnostic::{self, Constat, Gravite, bios::Guide};
use aria_pc::inventaire::{profil_utilisateur, system32};
use aria_pc::resume;
use aria_reglages::catalogue::catalogue;
use aria_reglages::fichiers;
use aria_reglages::moteur::{self, Categorie, Resume};
use aria_reglages::sauvegarde;
use aria_reglages::session::{self, Bilan, Contexte, Statut};
use aria_reglages::windows_gpu::exe_installe;
use aria_reglages::windows_reel::Windows;
use windows::Win32::System::Console::AllocConsole;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// L'argument par lequel l'exe ouvre la version console.
pub const ARGUMENT: &str = "--console";

const AIDE: &str = "\
Aria Cockpit (version console) : optimisation de Windows 11 et des réglages NVIDIA selon ton matériel

Utilisation (dans l'exe d'Aria Cockpit) :
  Aria-Cockpit.exe --console                       Diagnostic, état des réglages, choix, puis application
  Aria-Cockpit.exe --console --simulation          Montre tout ce qui serait proposé, sans rien modifier
  Aria-Cockpit.exe --console --restaurer [nom]     Revient aux valeurs d'une sauvegarde
  Aria-Cockpit.exe --console --aide                Affiche cette aide

Sauvegardes et rapports : %USERPROFILE%\\.Aria-Cockpit";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    Interactif,
    Simulation,
    /// Le nom de la sauvegarde, ou le choix dans la liste.
    Restaurer(Option<String>),
}

/// Lit les arguments qui suivent `--console` ; `None` : l'aide.
fn lire_les_arguments(arguments: &[String]) -> Option<Mode> {
    let Some(premier) = arguments.first() else {
        return Some(Mode::Interactif);
    };
    match (premier.to_lowercase().as_str(), arguments.len()) {
        ("--simulation" | "-s", 1) => Some(Mode::Simulation),
        ("--restaurer" | "-r", 1) => Some(Mode::Restaurer(None)),
        ("--restaurer" | "-r", 2) => arguments.get(1).map(|nom| Mode::Restaurer(Some(nom.clone()))),
        _ => None,
    }
}

/// « 1 3 5-7 » : les numéros choisis, de 1 à `nombre`, sans doublon. « tout » les prend tous, « d » ceux que
/// l'appli recommande (`par_defaut`, des numéros de 1 à `nombre`). `None` : rien d'utilisable.
fn lire_la_selection(ligne: &str, nombre: usize, par_defaut: &[usize]) -> Option<Vec<usize>> {
    let texte = ligne.trim().to_lowercase();
    if texte.is_empty() {
        return Some(Vec::new());
    }
    match texte.as_str() {
        "tout" | "t" => return Some((1..=nombre).collect()),
        "d" | "defaut" | "défaut" => return Some(par_defaut.to_vec()),
        _ => {}
    }
    let mut choisis: Vec<usize> = Vec::new();
    for morceau in texte.split([' ', ',', ';']).filter(|m| !m.is_empty()) {
        let (debut, fin) = match morceau.split_once('-') {
            Some((a, b)) => (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?),
            None => {
                let n = morceau.parse::<usize>().ok()?;
                (n, n)
            }
        };
        if debut == 0 || debut > fin || fin > nombre {
            return None;
        }
        choisis.extend(debut..=fin);
    }
    choisis.sort_unstable();
    choisis.dedup();
    Some(choisis)
}

fn nom_de_la_categorie(categorie: Categorie) -> &'static str {
    match categorie {
        Categorie::Windows => "Windows",
        Categorie::Batterie => "Batterie",
        Categorie::Nvidia => "NVIDIA",
        Categorie::Confidentialite => "Confidentialité",
        Categorie::Demarrage => "Démarrage",
        Categorie::Applis => "Applications",
    }
}

fn etiquette_de_la_gravite(gravite: Gravite) -> &'static str {
    match gravite {
        Gravite::Conforme => "[ok]       ",
        Gravite::Info => "[info]     ",
        Gravite::Attention => "[à corriger]",
        Gravite::Critique => "[urgent]   ",
    }
}

/// Le dossier de données de la personne, demandé à Windows et non à l'environnement : l'exe peut être élevé.
fn dossier_de_donnees() -> Result<std::path::PathBuf, String> {
    profil_utilisateur()
        .map(|p| p.join(".Aria-Cockpit"))
        .ok_or_else(|| "Le profil de la personne est introuvable.".to_owned())
}

struct Console<'a> {
    entree: std::io::StdinLock<'a>,
}

impl Console<'_> {
    /// Une ligne tapée, sans son retour ; vide si l'entrée est fermée.
    fn lire(&mut self) -> String {
        let _ = std::io::stdout().flush();
        let mut ligne = String::new();
        let _ = self.entree.read_line(&mut ligne);
        ligne.trim_end_matches(['\r', '\n']).to_owned()
    }

    /// Une question à laquelle on répond par « o » ; tout le reste vaut « non ».
    fn confirmer(&mut self, question: &str) -> bool {
        print!("{question} (o/N) : ");
        matches!(
            self.lire().trim().to_lowercase().as_str(),
            "o" | "oui" | "y" | "yes"
        )
    }

    /// Demande des numéros, trois fois au plus ; vide : rien n'est choisi.
    fn choisir(&mut self, invite: &str, nombre: usize, par_defaut: &[usize]) -> Vec<usize> {
        for _ in 0..3 {
            print!("{invite} : ");
            if let Some(choisis) = lire_la_selection(&self.lire(), nombre, par_defaut) {
                return choisis;
            }
            println!(
                "Je n'ai pas compris : tape des numéros (« 1 3 5-7 »), « tout », ou Entrée pour ne rien choisir."
            );
        }
        Vec::new()
    }

    fn attendre(&mut self) {
        println!("\nAppuie sur Entrée pour quitter…");
        let _ = self.lire();
    }
}

fn titre(texte: &str) {
    println!("\n== {texte} ==");
}

fn ecrire_le_materiel(rubriques: &[resume::Rubrique]) {
    titre("Ton matériel");
    for r in rubriques {
        println!("{:<22} {}", r.titre, r.principal);
        for d in &r.details {
            println!("{:<22} {d}", "");
        }
    }
}

fn ecrire_le_diagnostic(constats: &[Constat]) {
    titre("Diagnostic");
    for c in constats {
        println!(
            "{} {} : {}",
            etiquette_de_la_gravite(c.gravite),
            c.titre,
            c.detail
        );
        if let Some(conseil) = &c.conseil
            && c.gravite != Gravite::Conforme
        {
            println!("             → {conseil}");
        }
    }
}

fn ecrire_l_etat(lignes: &[Resume]) {
    titre("État actuel des réglages");
    let mut categorie_vue: Option<Categorie> = None;
    for r in lignes {
        if categorie_vue != Some(r.categorie) {
            println!("\n{}", nom_de_la_categorie(r.categorie));
            categorie_vue = Some(r.categorie);
        }
        let etat = if let Some(raison) = &r.sans_objet {
            format!("sans objet : {raison}")
        } else if let Some(erreur) = &r.erreur {
            format!("illisible : {erreur}")
        } else if r.a_changer {
            format!(
                "{} → {}",
                r.actuelle.as_deref().unwrap_or("?"),
                r.cible.as_deref().unwrap_or("?")
            )
        } else {
            format!("{} (déjà bon)", r.actuelle.as_deref().unwrap_or("?"))
        };
        println!("  {:<46} {etat}", r.nom);
    }
}

/// Le rapport texte d'un passage, rangé dans `Rapports`.
fn ecrire_le_rapport(donnees: &std::path::Path, mode: &Mode, notes: &[String], bilan: Option<&Bilan>) {
    let d = aria_pc::diagnostic::maintenant();
    let nom = format!(
        "console_{:04}-{:02}-{:02}_{:02}{:02}{:02}.txt",
        d.year(),
        u8::from(d.month()),
        d.day(),
        d.hour(),
        d.minute(),
        d.second()
    );
    let mut texte = format!("\u{feff}Aria Cockpit (console) : {mode:?}\n\n");
    for n in notes {
        texte.push_str(&format!("{n}\n"));
    }
    if let Some(b) = bilan {
        texte.push_str("\n== Résultat ==\n");
        for r in &b.resultats {
            let statut = if r.statut == Statut::Modifie {
                "[ok]"
            } else {
                "[échec]"
            };
            texte.push_str(&format!(
                "{statut} {} : {} → {}{}\n",
                r.nom,
                r.avant,
                r.apres,
                r.erreur.as_ref().map_or(String::new(), |e| format!(" ({e})"))
            ));
        }
        if let Some(s) = &b.sauvegarde {
            texte.push_str(&format!("\nSauvegarde des valeurs d'origine : {s}\n"));
        }
        texte.push_str(&format!("{}\n", b.point_message));
    }
    match fichiers::reecrire(&donnees.join("Rapports"), &nom, texte.as_bytes()) {
        Ok(chemin) => println!("\nRapport gardé : {}", chemin.display()),
        Err(e) => println!("\nRapport non gardé : {e}"),
    }
}

fn ecrire_le_bilan(bilan: &Bilan) {
    titre("Résultat");
    if let Some(erreur) = &bilan.erreur {
        println!("Rien n'a été modifié : {erreur}");
        return;
    }
    for r in &bilan.resultats {
        match r.statut {
            Statut::Modifie => println!("[ok]    {} : {} → {}", r.nom, r.avant, r.apres),
            Statut::Echec => println!(
                "[échec] {} : {}",
                r.nom,
                r.erreur.as_deref().unwrap_or("Windows a refusé")
            ),
        }
    }
    if let Some(s) = &bilan.sauvegarde {
        println!("\nValeurs d'origine sauvegardées : {s}");
    }
    println!(
        "{}{}",
        if bilan.point_cree {
            ""
        } else {
            "Point de restauration non créé : "
        },
        bilan.point_message
    );
}

/// Propose de redémarrer quand un réglage appliqué l'exige.
fn proposer_le_redemarrage(console: &mut Console<'_>, bilan: &Bilan) {
    if !bilan
        .resultats
        .iter()
        .any(|r| r.statut == Statut::Modifie && r.redemarrage)
    {
        return;
    }
    println!();
    println!("Enregistre ton travail avant de redémarrer.");
    if !console.confirmer("Redémarrer Windows maintenant, pour finir l'application des réglages ?") {
        return;
    }
    let Some(programme) = system32().map(|d| d.join("shutdown.exe")) else {
        println!("Le dossier de Windows est introuvable : redémarre toi-même.");
        return;
    };
    match std::process::Command::new(programme)
        .args(["/r", "/t", "10"])
        .status()
    {
        Ok(s) if s.success() => println!("Redémarrage dans 10 secondes… (pour l'annuler : shutdown /a)"),
        _ => println!("Windows a refusé : redémarre toi-même."),
    }
}

/// Le contexte d'une sauvegarde : le dossier des sauvegardes, l'heure, le nom du PC.
fn contexte_de<'a>(dossier: &'a std::path::Path, ordinateur: &'a str) -> Contexte<'a> {
    Contexte {
        dossier,
        quand: aria_pc::diagnostic::maintenant(),
        ordinateur,
    }
}

fn parcours(mode: &Mode, console: &mut Console<'_>) -> Result<(), String> {
    let donnees = dossier_de_donnees()?;
    let dossier_des_sauvegardes = donnees.join("Sauvegardes");
    let ordinateur = std::env::var("COMPUTERNAME").unwrap_or_default();
    println!("Analyse du matériel…");
    let mut profil = aria_pc::inventaire::collecter()?;
    if !eleve() {
        profil.limite_a_lire = aria_pc::charge::a_lire(&profil);
    }
    let guide = Guide::pour(&profil.carte_mere.fabricant, &mut profil.avertissements);
    let reglages = catalogue(&profil, &Windows, &donnees);
    let mut notes: Vec<String> = Vec::new();

    if let Mode::Restaurer(demande) = mode {
        return restaurer(
            demande.as_deref(),
            console,
            &reglages,
            &dossier_des_sauvegardes,
            &donnees,
            &ordinateur,
        );
    }

    ecrire_le_materiel(&resume::rubriques(&profil, &guide));
    ecrire_le_diagnostic(&diagnostic::diagnostiquer(
        &profil,
        &guide,
        diagnostic::aujourd_hui(),
    ));
    let lignes = moteur::planifier(&reglages, &Windows);
    let resumes: Vec<Resume> = lignes.iter().map(moteur::Ligne::resume).collect();
    ecrire_l_etat(&resumes);

    let a_changer: Vec<usize> = (0..lignes.len())
        .filter(|i| lignes.get(*i).is_some_and(moteur::Ligne::a_changer))
        .collect();
    if a_changer.is_empty() {
        println!("\nTous les réglages sont déjà à la bonne valeur : rien à changer.");
        notes.push("Rien à changer.".to_owned());
        ecrire_le_rapport(&donnees, mode, &notes, None);
        return Ok(());
    }
    titre("Changements proposés");
    for (rang, i) in a_changer.iter().enumerate() {
        if let Some(r) = resumes.get(*i) {
            println!(
                "{:>3}. {} : {} → {}",
                rang + 1,
                r.nom,
                r.actuelle.as_deref().unwrap_or("?"),
                r.cible.as_deref().unwrap_or("?")
            );
            if let Some(motif) = &r.motif {
                println!("       {motif}");
            }
        }
    }
    if *mode == Mode::Simulation {
        println!("\nSimulation : aucun réglage n'a été modifié.");
        notes.push(format!(
            "Simulation : {} changement(s) proposé(s), aucun appliqué.",
            a_changer.len()
        ));
        ecrire_le_rapport(&donnees, mode, &notes, None);
        return Ok(());
    }
    let recommandes: Vec<usize> = a_changer
        .iter()
        .enumerate()
        .filter(|(_, i)| resumes.get(**i).is_some_and(|r| r.coche))
        .map(|(rang, _)| rang + 1)
        .collect();
    println!(
        "\nTape les numéros à appliquer (« 1 3 5-7 »), « d » pour ceux que je recommande, « tout », ou Entrée pour annuler."
    );
    let choisis = console.choisir("Numéros", a_changer.len(), &recommandes);
    if choisis.is_empty() {
        println!("Aucun changement retenu : rien n'a été modifié.");
        notes.push("Aucun changement retenu.".to_owned());
        ecrire_le_rapport(&donnees, mode, &notes, None);
        return Ok(());
    }
    if !console.confirmer(&format!(
        "Appliquer {} changement(s) ? Les valeurs d'origine sont sauvegardées d'abord",
        choisis.len()
    )) {
        println!("Annulé : rien n'a été modifié.");
        notes.push("Annulé avant l'application.".to_owned());
        ecrire_le_rapport(&donnees, mode, &notes, None);
        return Ok(());
    }
    let retenues: Vec<moteur::Ligne<'_>> = choisis
        .iter()
        .filter_map(|n| a_changer.get(n - 1).and_then(|i| lignes.get(*i)))
        .map(|l| moteur::ligne(l.reglage, &Windows))
        .collect();
    let bilan = session::appliquer(
        &contexte_de(&dossier_des_sauvegardes, &ordinateur),
        &Windows,
        &retenues,
        "Avant optimisation (console)",
        &mut |fait, total, texte| println!("[{fait}/{total}] {texte}"),
    );
    ecrire_le_bilan(&bilan);
    ecrire_le_rapport(&donnees, mode, &notes, Some(&bilan));
    proposer_le_redemarrage(console, &bilan);
    Ok(())
}

fn restaurer(
    demande: Option<&str>,
    console: &mut Console<'_>,
    reglages: &[Box<dyn moteur::Reglage>],
    dossier: &std::path::Path,
    donnees: &std::path::Path,
    ordinateur: &str,
) -> Result<(), String> {
    let noms = sauvegarde::lister(dossier);
    if noms.is_empty() {
        println!("Aucune sauvegarde trouvée dans {}.", dossier.display());
        return Ok(());
    }
    let nom = match demande {
        Some(nom) => noms
            .iter()
            .find(|n| n.eq_ignore_ascii_case(nom))
            .cloned()
            .ok_or_else(|| format!("Aucune sauvegarde ne s'appelle « {nom} »."))?,
        None => {
            titre("Sauvegardes");
            for (rang, n) in noms.iter().enumerate() {
                match sauvegarde::charger(dossier, n) {
                    Ok(s) => println!(
                        "{:>3}. {} · {} · {} réglage(s)",
                        rang + 1,
                        s.created_at
                            .chars()
                            .take(16)
                            .collect::<String>()
                            .replace('T', " "),
                        s.reason,
                        s.entries.len()
                    ),
                    Err(_) => println!("{:>3}. {n} (illisible)", rang + 1),
                }
            }
            let choix = console.choisir("Quelle sauvegarde restaurer ? (un numéro)", noms.len(), &[]);
            match choix.as_slice() {
                [un] => noms.get(un - 1).cloned().ok_or("Choix hors de la liste.")?,
                _ => {
                    println!("Aucune sauvegarde choisie : rien n'a été modifié.");
                    return Ok(());
                }
            }
        }
    };
    let sauvegarde = sauvegarde::charger(dossier, &nom)?;
    let restaurables = session::examiner(reglages, &Windows, &sauvegarde);
    titre("Ce que la sauvegarde peut remettre");
    let possibles: Vec<usize> = (0..restaurables.len())
        .filter(|i| restaurables.get(*i).is_some_and(|r| r.impossible.is_none()))
        .collect();
    for (rang, r) in restaurables.iter().enumerate() {
        match &r.impossible {
            None => println!(
                "{:>3}. {} : {} → {}",
                possibles.iter().position(|p| *p == rang).map_or(0, |p| p + 1),
                r.nom,
                r.actuelle.as_deref().unwrap_or("?"),
                r.valeur.as_deref().unwrap_or("?")
            ),
            Some(raison) => println!("  -  {} : {raison}", r.nom),
        }
    }
    if possibles.is_empty() {
        println!("\nRien à remettre : tout est déjà en place, ou pas repris dans cette version.");
        return Ok(());
    }
    println!("\nTape les numéros à remettre (« 1 3 5-7 »), « tout », ou Entrée pour annuler.");
    let choisis = console.choisir("Numéros", possibles.len(), &[]);
    if choisis.is_empty()
        || !console.confirmer(&format!(
            "Remettre {} réglage(s) ? Les valeurs actuelles sont sauvegardées d'abord",
            choisis.len()
        ))
    {
        println!("Annulé : rien n'a été modifié.");
        return Ok(());
    }
    let ids: Vec<String> = choisis
        .iter()
        .filter_map(|n| possibles.get(n - 1).and_then(|i| restaurables.get(*i)))
        .map(|r| r.id.clone())
        .collect();
    let bilan = session::restaurer(
        &contexte_de(dossier, ordinateur),
        &Windows,
        reglages,
        &sauvegarde,
        &ids,
        &mut |fait, total, texte| println!("[{fait}/{total}] {texte}"),
    );
    ecrire_le_bilan(&bilan);
    ecrire_le_rapport(donnees, &Mode::Restaurer(Some(nom)), &[], Some(&bilan));
    proposer_le_redemarrage(console, &bilan);
    Ok(())
}

/// Ce lancement a-t-il les droits administrateur ?
pub(crate) fn eleve() -> bool {
    aria_coeur::canal::windows::decrire(std::process::id())
        .is_ok_and(|p| p.integrite >= aria_coeur::canal::windows::INTEGRITE_ELEVEE)
}

/// La ligne de commande de la relance avec les droits : bâtie d'après le mode lu, jamais recopiée des arguments.
fn ligne_de_relance(mode: &Mode) -> Result<String, String> {
    match mode {
        Mode::Restaurer(Some(nom)) => {
            if nom.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
                return Err(format!("Aucune sauvegarde ne s'appelle « {nom} »."));
            }
            Ok(format!("{ARGUMENT} --restaurer \"{nom}\""))
        }
        Mode::Restaurer(None) => Ok(format!("{ARGUMENT} --restaurer")),
        Mode::Interactif | Mode::Simulation => Ok(ARGUMENT.to_owned()),
    }
}

/// Relance l'exe installé avec les droits, après l'accord de Windows. Jamais un exe posé ailleurs : un programme sans
/// droits pourrait le remplacer et obtenir les droits à sa place.
fn relancer_avec_les_droits(mode: &Mode) -> Result<(), String> {
    let exe = exe_installe().map_err(|_| {
        "Installe Aria Cockpit pour régler le PC depuis la console, ou lance-la d'un terminal administrateur."
    })?;
    let parametres = HSTRING::from(ligne_de_relance(mode)?);
    let dossier = system32().ok_or("Le dossier de Windows est introuvable.")?;
    let fichier = HSTRING::from(exe.as_os_str());
    let dossier = HSTRING::from(dossier.as_os_str());
    // SAFETY : les chaînes vivent le temps de l'appel.
    #[allow(unsafe_code)]
    let code = unsafe { ShellExecuteW(None, w!("runas"), &fichier, &parametres, &dossier, SW_SHOWNORMAL) };
    if code.0 as isize > 32 {
        Ok(())
    } else {
        Err("Sans l'accord de Windows, rien ne peut être réglé : rien n'a été modifié.".to_owned())
    }
}

/// Lance la version console. L'exe est une fenêtre sans console : il s'en ouvre une.
pub fn lancer(arguments: &[String]) -> ExitCode {
    let mode = lire_les_arguments(arguments);
    // La simulation et l'aide ne modifient rien : elles restent sans droits.
    let mut refus = None;
    if let Some(mode @ (Mode::Interactif | Mode::Restaurer(_))) = &mode
        && !eleve()
    {
        match relancer_avec_les_droits(mode) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(e) => refus = Some(e),
        }
    }
    if eleve() {
        // Les rapports et les sauvegardes sont dans le profil : aucune jonction posée sans droits n'y est suivie.
        let _ = aria_coeur::reserve::windows::refuser_les_redirections();
    }
    // Déjà une console (exe de développement, lancé d'un terminal) : l'appel échoue, sans conséquence.
    // SAFETY : appel sans argument.
    #[allow(unsafe_code)]
    let _ = unsafe { AllocConsole() };
    let entree = std::io::stdin();
    let mut console = Console {
        entree: entree.lock(),
    };
    if let Some(refus) = refus {
        println!("{refus}");
        console.attendre();
        return ExitCode::FAILURE;
    }
    let Some(mode) = mode else {
        println!("{AIDE}");
        console.attendre();
        return ExitCode::SUCCESS;
    };
    titre(match &mode {
        Mode::Simulation => "Aria Cockpit : simulation (rien ne sera modifié)",
        Mode::Restaurer(_) => "Aria Cockpit : restauration",
        Mode::Interactif => "Aria Cockpit",
    });
    println!(
        "Ferme la fenêtre d'Aria Cockpit avant de régler le PC d'ici : les deux ne doivent pas agir ensemble."
    );
    let issue = parcours(&mode, &mut console);
    if let Err(e) = &issue {
        println!("\nImpossible : {e}");
    }
    console.attendre();
    if issue.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(texte: &[&str]) -> Vec<String> {
        texte.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn les_arguments_de_la_console_se_lisent() {
        assert_eq!(lire_les_arguments(&[]), Some(Mode::Interactif));
        assert_eq!(
            lire_les_arguments(&args(&["--simulation"])),
            Some(Mode::Simulation)
        );
        assert_eq!(lire_les_arguments(&args(&["-S"])), Some(Mode::Simulation));
        assert_eq!(
            lire_les_arguments(&args(&["--restaurer"])),
            Some(Mode::Restaurer(None))
        );
        assert_eq!(
            lire_les_arguments(&args(&["-r", "avant.json"])),
            Some(Mode::Restaurer(Some("avant.json".to_owned())))
        );
        for aide in [
            args(&["--aide"]),
            args(&["--simulation", "x"]),
            args(&["--restaurer", "a", "b"]),
            args(&["n'importe quoi"]),
        ] {
            assert_eq!(lire_les_arguments(&aide), None, "{aide:?}");
        }
    }

    #[test]
    fn la_selection_par_numeros_accepte_les_plages_et_refuse_le_reste() {
        assert_eq!(lire_la_selection("1 3 5-7", 8, &[]), Some(vec![1, 3, 5, 6, 7]));
        assert_eq!(lire_la_selection("3, 1;3", 4, &[]), Some(vec![1, 3]));
        assert_eq!(lire_la_selection("tout", 3, &[]), Some(vec![1, 2, 3]));
        assert_eq!(lire_la_selection("d", 5, &[1, 4]), Some(vec![1, 4]));
        assert_eq!(
            lire_la_selection("  ", 5, &[1]),
            Some(vec![]),
            "Entrée : rien n'est choisi"
        );
        for mauvaise in ["0", "9", "2-1", "1-9", "a", "1 deux", "-3", "1--2"] {
            assert_eq!(lire_la_selection(mauvaise, 8, &[]), None, "{mauvaise}");
        }
    }

    #[test]
    fn l_aide_dit_comment_lancer_la_console() {
        assert!(AIDE.contains("--console --simulation") && AIDE.contains("--restaurer"));
    }

    #[test]
    fn la_relance_ne_recopie_aucun_argument_qui_sortirait_de_ses_guillemets() {
        assert_eq!(ligne_de_relance(&Mode::Interactif), Ok("--console".to_owned()));
        assert_eq!(
            ligne_de_relance(&Mode::Restaurer(Some("backup_2026".to_owned()))),
            Ok("--console --restaurer \"backup_2026\"".to_owned())
        );
        for nom in ["a\" --simulation", "a\\", "a\nb"] {
            assert!(
                ligne_de_relance(&Mode::Restaurer(Some(nom.to_owned()))).is_err(),
                "{nom:?}"
            );
        }
    }
}
