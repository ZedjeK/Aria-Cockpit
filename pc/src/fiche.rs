//! La fiche du PC en HTML : une page autonome, sans script ni connexion, à garder ou à montrer. Tout ce qui vient de
//! la machine est échappé, et les noms du PC et de l'utilisateur peuvent être masqués.

use crate::diagnostic::{Constat, Gravite};
use crate::profil::Peripheriques;
use crate::resume::Rubrique;

const STYLE: &str = include_str!("fiche.css");

/// Les noms à remplacer quand les informations personnelles sont masquées.
#[derive(Debug, Clone, Default)]
pub struct Masque {
    pub pc: String,
    /// Le nom du compte et celui du dossier de profil.
    pub utilisateurs: Vec<String>,
}

/// De quoi écrire la fiche.
pub struct Entree<'a> {
    /// « 10/12/2026 à 21:30 ».
    pub quand: &'a str,
    pub version: &'a str,
    /// Le titre de la fiche : le nom du PC, ou à défaut son modèle.
    pub titre: &'a str,
    /// Une ligne sous le titre : Windows, processeur, carte graphique.
    pub sous_titre: &'a str,
    pub rubriques: &'a [Rubrique],
    pub peripheriques: &'a Peripheriques,
    pub constats: &'a [Constat],
    pub acces_bios: &'a str,
    pub masque: Option<&'a Masque>,
}

/// Remplace le mot entier, sans tenir compte de la casse.
fn remplacer_le_mot(texte: &str, mot: &str, remplacement: &str) -> String {
    // Trop court, on masquerait des mots ordinaires.
    if mot.chars().count() < 3 {
        return texte.to_owned();
    }
    let voulu: Vec<char> = mot.chars().flat_map(char::to_lowercase).collect();
    let lettres: Vec<char> = texte.chars().collect();
    let mut resultat = String::with_capacity(texte.len());
    let mut i = 0;
    while let Some(&c) = lettres.get(i) {
        let fin = i + voulu.len();
        let trouve = lettres.get(i..fin).is_some_and(|tranche| {
            tranche
                .iter()
                .flat_map(|c| c.to_lowercase())
                .eq(voulu.iter().copied())
        }) && !i
            .checked_sub(1)
            .and_then(|avant| lettres.get(avant))
            .is_some_and(|c| c.is_alphanumeric())
            && !lettres.get(fin).is_some_and(|c| c.is_alphanumeric());
        if trouve {
            resultat.push_str(remplacement);
            i = fin;
        } else {
            resultat.push(c);
            i += 1;
        }
    }
    resultat
}

struct Page<'a> {
    html: String,
    masque: Option<&'a Masque>,
}

impl Page<'_> {
    fn brut(&mut self, html: &str) {
        self.html.push_str(html);
    }

    /// Un texte venu de la machine : masqué, puis échappé.
    fn texte(&mut self, texte: &str) {
        let mut net = texte.to_owned();
        if let Some(masque) = self.masque {
            net = remplacer_le_mot(&net, &masque.pc, "[PC]");
            for utilisateur in &masque.utilisateurs {
                net = remplacer_le_mot(&net, utilisateur, "[utilisateur]");
            }
        }
        for c in net.chars() {
            match c {
                '&' => self.html.push_str("&amp;"),
                '<' => self.html.push_str("&lt;"),
                '>' => self.html.push_str("&gt;"),
                '"' => self.html.push_str("&quot;"),
                '\'' => self.html.push_str("&#39;"),
                _ => self.html.push(c),
            }
        }
    }

    /// `<balise>texte</balise>`.
    fn element(&mut self, ouvrante: &str, texte: &str, fermante: &str) {
        self.brut(ouvrante);
        self.texte(texte);
        self.brut(fermante);
    }

    fn constat(&mut self, constat: &Constat) {
        let classe = match constat.gravite {
            Gravite::Critique => "sev-critical",
            Gravite::Attention => "sev-warning",
            Gravite::Info | Gravite::Conforme => "sev-info",
        };
        self.brut(&format!("<article class=\"finding {classe}\">\n"));
        self.element("<h4>", &constat.titre, "</h4>\n");
        self.element("<p>", &constat.detail, "</p>\n");
        if let Some(conseil) = &constat.conseil {
            self.element("<p class=\"advice\">→ ", conseil, "</p>\n");
        }
        if !constat.etapes.is_empty() {
            self.brut("<ol>\n");
            for etape in &constat.etapes {
                self.element("<li>", etape, "</li>\n");
            }
            self.brut("</ol>\n");
        }
        self.brut("</article>\n");
    }
}

/// L'anneau des points conformes, aux mêmes seuils que l'appli : un tiers, deux tiers.
fn anneau(conformes: usize, total: usize) -> String {
    const TOUR: f64 = 2.0 * std::f64::consts::PI * 52.0;
    let part = if total == 0 {
        0.0
    } else {
        conformes as f64 / total as f64
    };
    let niveau = if part <= 1.0 / 3.0 {
        "low"
    } else if part <= 2.0 / 3.0 {
        "medium"
    } else {
        "high"
    };
    format!(
        "<div class=\"ring {niveau}\">\n<svg viewBox=\"0 0 120 120\" aria-hidden=\"true\">\n<circle class=\"track\" cx=\"60\" cy=\"60\" r=\"52\"/>\n<circle class=\"arc\" cx=\"60\" cy=\"60\" r=\"52\" stroke-dasharray=\"{:.1} {TOUR:.1}\" transform=\"rotate(-90 60 60)\"/>\n</svg>\n<div class=\"ring-text\"><span class=\"score\">{conformes}</span><span class=\"total\">/{total}</span><div class=\"label\">CONFORMES</div></div>\n</div>\n",
        part * TOUR
    )
}

/// La page entière.
#[must_use]
pub fn ecrire(entree: &Entree<'_>) -> String {
    let de = |gravites: &[Gravite]| -> Vec<&Constat> {
        let mut retenus: Vec<&Constat> = entree
            .constats
            .iter()
            .filter(|c| gravites.contains(&c.gravite))
            .collect();
        retenus.sort_by_key(|c| std::cmp::Reverse(c.gravite));
        retenus
    };
    let a_corriger = de(&[Gravite::Critique, Gravite::Attention]);
    let infos = de(&[Gravite::Info]);
    let conformes = de(&[Gravite::Conforme]);
    let total = entree.constats.len();

    let mut page = Page {
        html: String::with_capacity(32 * 1024),
        masque: entree.masque,
    };
    page.brut("<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\">\n");
    page.brut("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n");
    page.brut("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let titre = if entree.masque.is_some() {
        "Fiche PC".to_owned()
    } else {
        format!("Fiche PC · {}", entree.titre)
    };
    page.element("<title>", &titre, "</title>\n");
    page.brut("<style>");
    page.brut(STYLE);
    page.brut("</style>\n</head>\n<body>\n<main>\n<header class=\"hero\">\n<div class=\"hero-text\">\n");
    page.element("<div class=\"tag\">ARIA · FICHE PC · ", entree.quand, "</div>\n");
    page.element("<h1>", entree.titre, "</h1>\n");
    page.element("<p class=\"muted\">", entree.sous_titre, "</p>\n");
    page.brut("<div class=\"counters\">");
    for (nombre, libelle, couleur) in [
        (a_corriger.len(), "À CORRIGER", "orange"),
        (infos.len(), "POUR INFO", "cyan"),
        (conformes.len(), "CONFORMES", "teal"),
    ] {
        page.brut(&format!(
            "<div class=\"counter\"><div class=\"value {couleur}\">{nombre}</div><div class=\"label\">{libelle}</div></div>"
        ));
    }
    page.brut("</div>\n</div>\n");
    page.brut(&anneau(conformes.len(), total));
    page.brut("</header>\n<h2>Matériel</h2>\n<div class=\"grid\">\n");
    for rubrique in entree.rubriques {
        page.brut("<section class=\"card\">\n");
        page.element("<h4>", &rubrique.titre, "</h4>\n");
        page.element(
            "<p><strong>",
            &rubrique.principal,
            "</strong></p>\n<ul class=\"details\">\n",
        );
        for detail in &rubrique.details {
            page.element("<li>", detail, "</li>\n");
        }
        page.brut("</ul>\n</section>\n");
    }
    let branches = [
        ("Souris", &entree.peripheriques.souris[..]),
        ("Claviers", &entree.peripheriques.claviers[..]),
        ("Manettes", &entree.peripheriques.manettes[..]),
        ("Audio", &entree.peripheriques.audio[..]),
        (
            "Imprimantes",
            entree.peripheriques.imprimantes.as_deref().unwrap_or_default(),
        ),
    ];
    if branches.iter().any(|(_, noms)| !noms.is_empty()) {
        page.brut("<section class=\"card\">\n<h4>Périphériques</h4>\n<dl>\n");
        for (genre, noms) in branches.iter().filter(|(_, noms)| !noms.is_empty()) {
            page.element("<dt>", genre, "</dt>");
            page.element("<dd>", &noms.join(", "), "</dd>\n");
        }
        page.brut("</dl>\n</section>\n");
    }
    page.brut("</div>\n<h2>Diagnostic</h2>\n");
    for (titre, constats) in [("À corriger", &a_corriger), ("Pour information", &infos)] {
        if !constats.is_empty() {
            page.element("<h3>", titre, "</h3>\n");
            for constat in constats {
                page.constat(constat);
            }
        }
    }
    if !conformes.is_empty() {
        // Liste visible, pas repliée : elle doit aussi paraître à l'impression.
        page.brut(&format!(
            "<h3>Conformes ({})</h3>\n<div class=\"card\"><ul class=\"ok-list\">\n",
            conformes.len()
        ));
        for constat in &conformes {
            page.element("<li><span class=\"dot teal\"></span>", &constat.titre, "</li>\n");
        }
        page.brut("</ul></div>\n");
    }
    if entree.constats.iter().any(|c| c.bios) {
        page.element(
            "<p class=\"note\">",
            entree.acces_bios,
            " Modifier un réglage à la fois ; « Load Optimized Defaults » remet tout par défaut.</p>\n",
        );
    }
    page.element("<footer>Généré par Aria Cockpit ", entree.version, "");
    page.element(" le ", entree.quand, ".");
    if entree.masque.is_some() {
        page.brut(" Informations personnelles masquées (nom du PC et de l'utilisateur).");
    }
    page.brut(" Diagnostic en lecture seule : rien n'est modifié sans validation.</footer>\n</main>\n</body>\n</html>\n");
    page.html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fiche(masque: Option<&Masque>) -> String {
        let rubriques = [Rubrique {
            titre: "Réseau".to_owned(),
            principal: "<script>alert(1)</script>".to_owned(),
            details: vec!["Partage de TOUR-JEREMY pour Jeremy".to_owned()],
        }];
        let constats = [Constat {
            titre: "Un point".to_owned(),
            gravite: Gravite::Attention,
            ..Constat::default()
        }];
        ecrire(&Entree {
            quand: "10/12/2026 à 21:30",
            version: "0.31.0",
            titre: "TOUR-JEREMY",
            sous_titre: "Windows 11",
            rubriques: &rubriques,
            peripheriques: &Peripheriques::default(),
            constats: &constats,
            acces_bios: "",
            masque,
        })
    }

    #[test]
    fn rien_de_ce_qui_vient_de_la_machine_ne_devient_du_html() {
        let html = fiche(None);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("default-src 'none'"));
        assert!(html.contains("À CORRIGER"));
        assert!(html.contains("TOUR-JEREMY"));
    }

    #[test]
    fn les_noms_du_pc_et_de_l_utilisateur_se_masquent_partout() {
        let masque = Masque {
            pc: "Tour-Jeremy".to_owned(),
            utilisateurs: vec!["jeremy".to_owned()],
        };
        let html = fiche(Some(&masque));
        assert!(!html.to_lowercase().contains("jeremy"), "{html}");
        assert!(html.contains("Partage de [PC] pour [utilisateur]"));
        assert!(html.contains("<title>Fiche PC</title>"));
    }

    #[test]
    fn seul_le_mot_entier_est_masque() {
        assert_eq!(remplacer_le_mot("Ana et Anatole", "ana", "X"), "X et Anatole");
        assert_eq!(remplacer_le_mot("a b ab", "ab", "X"), "a b ab");
    }
}
