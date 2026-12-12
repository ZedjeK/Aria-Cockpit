//! Le rapport texte d'un passage de l'assistant : conclusion d'Aria, départ et résultat, déroulé palier par palier avec
//! la raison de chaque verdict, contrôles et garde-fous. Il ne s'écrit pas lui-même : il rend le texte.

use aria_pc::incidents::Incident;
use aria_pc::reglage_gpu::EtatGpu;
use time::OffsetDateTime;

use super::banc::Stabilite;
use super::ecran::Ligne;
use super::equilibre::Equilibre;
use super::mesure::Statistiques;
use super::paliers::Objectif;
use super::verdict::{Avis, Genre};

/// Partie du parcours à laquelle appartient une étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Depart,
    Recherche,
    Memoire,
    Watts,
    Validation,
    Controle,
}

/// Ce que l'assistant a conclu d'une étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Reference,
    Stable,
    Instable,
    PasPlusRapide,
    Garde,
    NonJuge,
    Info,
}

impl Verdict {
    fn texte(self) -> &'static str {
        match self {
            Self::Reference => "référence",
            Self::Stable => "stable",
            Self::Instable => "instable",
            Self::PasPlusRapide => "pas plus rapide",
            Self::Garde => "gardé à ta demande",
            Self::NonJuge => "non jugé",
            Self::Info => "",
        }
    }
}

/// Ce que la mesure d'une étape a relevé.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Chiffres {
    pub fps: Option<f64>,
    /// Débit de la mémoire, en Go/s.
    pub debit: Option<f64>,
    pub watts: Option<f64>,
    pub temperature: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Etape {
    pub le: OffsetDateTime,
    pub moment: Moment,
    /// « Palier 3 », « Validation 15 min », « Auto-contrôle des tests ».
    pub libelle: String,
    pub reglage: EtatGpu,
    pub verdict: Verdict,
    pub detail: String,
    pub chiffres: Chiffres,
}

/// Tout ce qu'un passage laisse au rapport.
#[derive(Debug, Clone)]
pub struct Passage {
    pub objectif: Objectif,
    pub carte: String,
    pub pilote: String,
    pub debut: OffsetDateTime,
    pub fin: OffsetDateTime,
    pub source: String,
    /// Le réglage d'avant l'assistant, remis par « Tout annuler ».
    pub avant: EtatGpu,
    pub depart: EtatGpu,
    pub resultat: EtatGpu,
    pub interrompu: bool,
    /// La phrase de fin affichée.
    pub issue: String,
    pub valide: bool,
    pub reference: Option<Statistiques>,
    pub reference_fps: Option<f64>,
    pub resultat_stats: Option<Statistiques>,
    pub resultat_fps: Option<f64>,
    pub resultat_controle: Option<Stabilite>,
    /// L'Équilibre enregistré avant ce passage.
    pub precedent: Option<Equilibre>,
    pub avis: Option<Avis>,
    pub etapes: Vec<Etape>,
    pub notes: Vec<String>,
    pub incidents: Vec<Incident>,
}

#[must_use]
pub fn nom_du_mode(objectif: Objectif) -> &'static str {
    match objectif {
        Objectif::Equilibre => "Équilibre",
        Objectif::Economie => "Économie",
        Objectif::Performance => "Performance",
        Objectif::Memoire => "Mémoire",
    }
}

impl Etape {
    /// La ligne du tableau des résultats ; `None` pour une simple information.
    #[must_use]
    pub fn ligne(&self) -> Option<Ligne> {
        let (verdict, ton) = match self.verdict {
            Verdict::Reference => ("référence", "reference"),
            Verdict::Stable => ("stable", "bon"),
            Verdict::Garde => ("gardé", "bon"),
            Verdict::Instable => ("refusé", "refus"),
            Verdict::PasPlusRapide => ("pas plus rapide", "refus"),
            Verdict::NonJuge => ("non jugé", "neutre"),
            Verdict::Info => return None,
        };
        let e = &self.reglage;
        let mut reglage = vec![format!("GPU {:+}", e.decalage_coeur)];
        if e.decalage_memoire != 0 {
            reglage.push(format!("mém. {:+}", e.decalage_memoire));
        }
        if e.plafond_mhz != 0 {
            reglage.push(format!("plafond {}", e.plafond_mhz));
        }
        reglage.push(format!("{} W", e.puissance_mw / 1000));
        let c = self.chiffres;
        let tiret = || "–".to_owned();
        Some(Ligne {
            etape: self.libelle.clone(),
            reglage: reglage.join(" · "),
            mesure: c
                .fps
                .map(|f| format!("{} FPS", virgule(f)))
                .or_else(|| c.debit.map(|d| format!("{d:.0} Go/s")))
                .unwrap_or_else(tiret),
            watts: c.watts.map_or_else(tiret, |w| format!("{w:.0} W")),
            temperature: c.temperature.map_or_else(tiret, |t| format!("{t} °C")),
            verdict,
            ton,
            cause: if ton == "refus" {
                self.detail.clone()
            } else {
                String::new()
            },
        })
    }
}

/// « +3 W », « -45 W », « +0 W ».
#[must_use]
pub fn ecart(apres: f64, avant: f64, unite: &str) -> String {
    let rond = (apres - avant).round();
    if rond < 0.0 {
        format!("{rond:.0} {unite}")
    } else {
        format!("+{:.0} {unite}", rond.abs())
    }
}

fn virgule(valeur: f64) -> String {
    format!("{valeur:.1}").replace('.', ",")
}

fn pour_cent(valeur: f64) -> String {
    let texte = virgule(valeur);
    if valeur >= 0.05 {
        format!("+{texte}")
    } else {
        texte
    }
}

fn signe(valeur: i32) -> String {
    format!("{valeur:+}")
}

fn heure(le: OffsetDateTime) -> String {
    format!("{:02}:{:02}", le.hour(), le.minute())
}

impl Passage {
    fn change(&self) -> bool {
        !self.resultat.meme_reglage(&self.avant)
    }

    /// FPS du résultat, du départ et l'écart en pour cent.
    fn fps(&self) -> Option<(f64, f64, f64)> {
        let (apres, avant) = self.resultat_fps.zip(self.reference_fps.filter(|f| *f > 0.0))?;
        Some((apres, avant, (apres - avant) / avant * 100.0))
    }

    fn incidents_resumes(&self) -> String {
        let mut genres: Vec<_> = self.incidents.iter().map(|i| i.genre).collect();
        genres.sort_by(|a, b| b.cmp(a));
        genres.dedup();
        genres
            .iter()
            .map(|g| {
                format!(
                    "{} × {}",
                    self.incidents.iter().filter(|i| i.genre == *g).count(),
                    g.decrire()
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// « Équilibre validé · 320 W · plafond 2685 MHz · … · 104,8 FPS (+6,7 %) · 304 W (-11 W) ».
    #[must_use]
    pub fn bilan(&self) -> String {
        let mode = nom_du_mode(self.objectif);
        if self.interrompu {
            return format!("{mode} interrompu avant la fin");
        }
        if !self.change() {
            return format!("{mode} : aucun réglage retenu");
        }
        let etat = if self.valide { "validé" } else { "non validé" };
        let mut morceaux = vec![format!("{mode} {etat} · {}", self.resultat.decrire())];
        if let Some((apres, _, part)) = self.fps() {
            morceaux.push(format!("{} FPS ({} %)", virgule(apres), pour_cent(part)));
        }
        if let Some((apres, avant)) = self
            .resultat_stats
            .and_then(|s| s.puissance_moyenne)
            .zip(self.reference.and_then(|s| s.puissance_moyenne))
        {
            morceaux.push(format!("{apres:.0} W ({})", ecart(apres, avant, "W")));
        }
        morceaux.join(" · ")
    }

    /// La conclusion d'Aria, phrase par phrase.
    #[must_use]
    pub fn conclusion(&self) -> Vec<String> {
        let mut lignes = vec![self.ce_qui_est_en_place()];
        self.mesures(&mut lignes);
        if let Some(avis) = &self.avis {
            lignes.push(format!(
                "Avis sur Performance : {}. {}",
                avis.titre,
                avis.details.join(" ")
            ));
        }
        for moment in [Moment::Recherche, Moment::Memoire, Moment::Watts] {
            lignes.extend(self.limite_atteinte(moment));
        }
        self.validation(&mut lignes);
        self.comparaison(&mut lignes);
        let non_juges = self
            .etapes
            .iter()
            .filter(|e| e.verdict == Verdict::NonJuge)
            .count();
        if non_juges > 0 {
            lignes.push(format!(
                "{non_juges} mesure(s) non jugée(s) puis refaite(s) ou abandonnée(s) : voir le déroulé."
            ));
        }
        if !self.incidents.is_empty() {
            lignes.push(format!(
                "Windows a noté des incidents du pilote pendant l'assistant ({}) : si un palier n'a pas été vu \
                 instable, reviens d'origine et refais l'assistant.",
                self.incidents_resumes()
            ));
        }
        let deconseille = self
            .avis
            .as_ref()
            .is_some_and(|a| a.genre == Genre::NeVautPasLeCoup);
        if !self.interrompu
            && self.change()
            && (self.valide || self.objectif != Objectif::Equilibre)
            && !deconseille
        {
            lignes.push(
                "Conseil : enregistre-le comme profil, et garde-le au démarrage s'il te convient. Refais l'assistant \
                 après une mise à jour du pilote NVIDIA, ou si un jeu ou une IA locale plante avec ce réglage."
                    .to_owned(),
            );
        }
        lignes
    }

    fn ce_qui_est_en_place(&self) -> String {
        if (self.interrompu || !self.change()) && !self.issue.is_empty() {
            return self.issue.clone();
        }
        if self.interrompu {
            return format!(
                "Assistant abandonné : la carte est revenue à son réglage d'avant ({}).",
                self.avant.decrire()
            );
        }
        if !self.change() {
            return "Aucun palier n'a tenu : la carte est revenue à son réglage de départ.".to_owned();
        }
        let etat = if self.valide {
            "validé"
        } else {
            "terminé sans validation"
        };
        format!(
            "{} {etat} : {}.",
            nom_du_mode(self.objectif),
            self.resultat.decrire()
        )
    }

    fn mesures(&self, lignes: &mut Vec<String>) {
        let (Some(avant), Some(apres)) = (self.reference, self.resultat_stats) else {
            return;
        };
        if self.interrompu || !self.change() {
            return;
        }
        let fps = self.fps();
        let watts = apres.puissance_moyenne.zip(avant.puissance_moyenne);
        let mut releve = Vec::new();
        if let Some((f, base, part)) = fps {
            releve.push(format!(
                "{} FPS au banc contre {} au départ ({} %)",
                virgule(f),
                virgule(base),
                pour_cent(part)
            ));
        }
        if let Some((w, base)) = watts {
            releve.push(format!("{w:.0} W contre {base:.0} W ({})", ecart(w, base, "W")));
        }
        releve.push(format!(
            "{:.0} MHz de moyenne contre {:.0} MHz",
            apres.frequence_moyenne, avant.frequence_moyenne
        ));
        releve.push(format!(
            "{} °C au plus contre {} °C",
            apres.temperature_max, avant.temperature_max
        ));
        lignes.push(format!("Mesuré : {}.", releve.join(", ")));
        if avant.part_bridee_puissance > 0.2 || apres.part_bridee_puissance > 0.2 {
            lignes.push(format!(
                "Bridée par sa limite de puissance {:.0} % du temps, contre {:.0} % au départ.",
                apres.part_bridee_puissance * 100.0,
                avant.part_bridee_puissance * 100.0
            ));
        }
        let watts = watts.map(|(w, base)| w - base);
        match (self.objectif, fps, watts) {
            (Objectif::Equilibre, Some((_, _, part)), Some(w)) => lignes.push(
                if part >= 1.0 && w <= 0.0 {
                    "Plus rapide et moins gourmande à la fois : c'est le résultat d'un undervolt réussi."
                } else if part > -1.0 && w < 0.0 {
                    "Les mêmes performances pour moins de watts : l'objectif d'Équilibre est atteint."
                } else if part <= -1.0 {
                    "Un peu moins de FPS qu'au départ : le plafond retient la carte. Si tu vises les FPS, essaie \
                     Performance."
                } else {
                    "Plus rapide, mais en consommant plus : le gain vient du décalage plus que de l'économie."
                }
                .to_owned(),
            ),
            (Objectif::Economie, _, Some(w)) => {
                let degres = f64::from(apres.temperature_max) - f64::from(avant.temperature_max);
                let pour = fps.map_or_else(String::new, |(_, _, part)| {
                    format!(" pour {} % de FPS", pour_cent(part))
                });
                lignes.push(format!(
                    "Économie : {} et {}{pour}.",
                    ecart(w, 0.0, "W"),
                    ecart(degres, 0.0, "°C")
                ));
            }
            _ => {}
        }
    }

    /// Le réglage que la partie du parcours fait varier : « +145 MHz », « 2550 MHz », « 250 W ».
    fn variable(&self, moment: Moment, reglage: &EtatGpu) -> String {
        let watts = || format!("{} W", reglage.puissance_mw / 1000);
        match (moment, self.objectif) {
            (Moment::Memoire, _) => format!("{} MHz", signe(reglage.decalage_memoire)),
            (Moment::Watts, _) => watts(),
            (_, Objectif::Economie) if self.depart.plafond_mhz != 0 => {
                format!("{} MHz", reglage.plafond_mhz)
            }
            (_, Objectif::Economie) => watts(),
            _ => format!("{} MHz", signe(reglage.decalage_coeur)),
        }
    }

    /// « Décalage GPU : +160 MHz est le plus haut palier passé ; +175 MHz a échoué (…). Retenu : +145 MHz… »
    fn limite_atteinte(&self, moment: Moment) -> Option<String> {
        let etapes: Vec<&Etape> = self.etapes.iter().filter(|e| e.moment == moment).collect();
        let economie = self.objectif == Objectif::Economie;
        let watts = moment == Moment::Watts || (economie && self.depart.plafond_mhz == 0);
        // Croît avec l'audace du palier, quel que soit le réglage qui varie.
        let audace = |e: &EtatGpu| match moment {
            Moment::Memoire => i64::from(e.decalage_memoire),
            _ if watts => -i64::from(e.puissance_mw),
            _ if economie => -i64::from(e.plafond_mhz),
            _ => i64::from(e.decalage_coeur),
        };
        let passe = etapes
            .iter()
            .filter(|e| matches!(e.verdict, Verdict::Stable | Verdict::Garde))
            .max_by_key(|e| audace(&e.reglage));
        let refus = etapes
            .iter()
            .filter(|e| matches!(e.verdict, Verdict::Instable | Verdict::PasPlusRapide))
            .min_by_key(|e| audace(&e.reglage));
        let nom = match moment {
            Moment::Memoire => "Mémoire",
            _ if watts => "Limite de puissance",
            _ if economie => "Plafond",
            _ => "Décalage GPU",
        };
        let mut parts = Vec::new();
        if let Some(p) = passe {
            let rang = if watts || (economie && moment == Moment::Recherche) {
                "plus bas palier accepté"
            } else {
                "plus haut palier passé"
            };
            parts.push(format!("{} est le {rang}", self.variable(moment, &p.reglage)));
        }
        if let Some(r) = refus {
            let quoi = if r.verdict == Verdict::PasPlusRapide {
                "n'allait pas plus vite"
            } else {
                "a échoué"
            };
            // La raison seule : les mesures qui la suivent restent dans le déroulé.
            let raison = r.detail.split(" ; ").next().filter(|d| !d.is_empty());
            let raison = raison.map_or_else(String::new, |d| format!(" ({d})"));
            parts.push(format!("{} {quoi}{raison}", self.variable(moment, &r.reglage)));
        }
        if parts.is_empty() {
            return None;
        }
        let retenu = self.variable(moment, &self.resultat);
        let marge = match passe {
            Some(p) if audace(&self.resultat) < audace(&p.reglage) => {
                format!(" Retenu : {retenu}, un cran de marge sous le dernier palier passé.")
            }
            Some(_) => format!(" Retenu : {retenu}."),
            None => String::new(),
        };
        Some(format!("{nom} : {}.{marge}", parts.join(" ; ")))
    }

    fn validation(&self, lignes: &mut Vec<String>) {
        let validation = self.etapes.iter().rev().find(|e| e.moment == Moment::Validation);
        if self.valide {
            let calcul = self
                .resultat_controle
                .as_ref()
                .is_some_and(|c| c.executions_calcul > 0);
            let suite = if calcul {
                ", puis calcul et mémoire vérifiés sur la carte chaude."
            } else {
                "."
            };
            lignes.push(format!(
                "Validation réussie : 15 minutes sur le réglage retenu sans plantage ni erreur{suite}"
            ));
        } else if let Some(echec) = validation.filter(|e| e.verdict == Verdict::Instable) {
            lignes.push(format!(
                "La validation a échoué ({}) : le réglage a reculé d'un cran. Relance la validation avant de le garder.",
                echec.detail
            ));
        } else if !self.interrompu && self.change() && self.objectif == Objectif::Equilibre {
            lignes.push(
                "Ce réglage n'a pas passé la validation de 15 minutes : ne le garde pas au démarrage avant de l'avoir \
                 validé."
                    .to_owned(),
            );
        }
    }

    fn comparaison(&self, lignes: &mut Vec<String>) {
        if self.objectif != Objectif::Equilibre || self.interrompu || !self.change() {
            return;
        }
        let Some((precedent, ancien)) = self.precedent.as_ref().and_then(|p| Some((p, p.reglage()?))) else {
            return;
        };
        let quand = format!("l'Équilibre du {}", precedent.jour());
        let pilote = if precedent.driver_version.is_empty() || precedent.driver_version == self.pilote {
            String::new()
        } else {
            format!(
                " Le pilote a changé entre-temps ({} → {}), ce qui peut déplacer la courbe.",
                precedent.driver_version, self.pilote
            )
        };
        let nouveau = &self.resultat;
        lignes.push(if ancien.meme_reglage(nouveau) {
            format!("Même réglage que {quand} : le résultat se reproduit, bon signe de fiabilité.{pilote}")
        } else if ancien.decalage_coeur == nouveau.decalage_coeur && ancien.plafond_mhz == nouveau.plafond_mhz
        {
            format!(
                "Même décalage GPU que {quand} ({} MHz) ; seule la mémoire diffère ({} → {} MHz).{pilote}",
                signe(ancien.decalage_coeur),
                signe(ancien.decalage_memoire),
                signe(nouveau.decalage_memoire)
            )
        } else {
            format!("Différent de {quand} ({}).{pilote}", ancien.decrire())
        });
    }

    fn tableau(&self, texte: &mut Vec<String>) {
        let mut colonnes = vec![("Départ", self.reference, self.reference_fps)];
        if self.objectif != Objectif::Equilibre
            && let Some(p) = &self.precedent
        {
            colonnes.push(("Équilibre", p.result_stats, p.result_fps));
        }
        colonnes.push(("Résultat", self.resultat_stats, self.resultat_fps));
        if colonnes.iter().all(|c| c.1.is_none()) {
            return;
        }
        type Case = fn(Statistiques, Option<f64>) -> Option<String>;
        let rangees: [(&str, Case); 6] = [
            ("FPS moyens (banc)", |_, fps| fps.map(virgule)),
            ("Fréquence moyenne", |s, _| {
                Some(format!("{:.0} MHz", s.frequence_moyenne))
            }),
            ("Consommation moyenne", |s, _| {
                s.puissance_moyenne.map(|w| format!("{w:.0} W"))
            }),
            ("Bridée en puissance", |s, _| {
                Some(format!("{:.0} % du temps", s.part_bridee_puissance * 100.0))
            }),
            ("Température max", |s, _| {
                Some(format!("{} °C", s.temperature_max))
            }),
            ("Charge GPU moyenne", |s, _| {
                Some(format!("{:.0} %", s.charge_moyenne))
            }),
        ];
        let ligne = |nom: &str, cases: Vec<String>| {
            let cases: String = cases.iter().map(|c| format!("{c:<18}")).collect();
            format!("  {nom:<24}{cases}").trim_end().to_owned()
        };
        texte.push(String::new());
        texte.push(ligne("", colonnes.iter().map(|c| c.0.to_owned()).collect()));
        for (nom, case) in rangees {
            let cases: Vec<Option<String>> = colonnes
                .iter()
                .map(|(_, stats, fps)| stats.and_then(|s| case(s, *fps)))
                .collect();
            if cases.iter().any(Option::is_some) {
                let cases = cases
                    .into_iter()
                    .map(|c| c.unwrap_or_else(|| "–".to_owned()))
                    .collect();
                texte.push(ligne(nom, cases));
            }
        }
    }

    /// Le texte complet du rapport ; `ordinateur` est le nom du PC.
    #[must_use]
    pub fn texte(&self, ordinateur: &str) -> String {
        let mut t = vec![
            format!(
                "Aria Cockpit — réglage GPU du {:02}/{:02}/{} à {} — {ordinateur}",
                self.fin.day(),
                u8::from(self.fin.month()),
                self.fin.year(),
                heure(self.fin)
            ),
            format!("Mode : assistant {}", nom_du_mode(self.objectif)),
            format!("Bilan : {}", self.bilan()),
            String::new(),
            "== CARTE ==".to_owned(),
            format!("  {} · pilote {}", self.carte, self.pilote),
            format!("  Mesures : {}", self.source),
            format!(
                "  Durée : {} → {} ({} min)",
                heure(self.debut),
                heure(self.fin),
                (self.fin - self.debut).whole_minutes()
            ),
            String::new(),
            "== CONCLUSION D'ARIA ==".to_owned(),
        ];
        t.extend(self.conclusion().into_iter().map(|l| format!("  - {l}")));
        t.push(String::new());
        t.push("== DÉPART ET RÉSULTAT ==".to_owned());
        t.push(format!("  Avant l'assistant : {}", self.avant.decrire()));
        t.push(format!("  Départ des mesures : {}", self.depart.decrire()));
        if self.objectif != Objectif::Equilibre
            && let Some(equilibre) = self.precedent.as_ref().and_then(Equilibre::reglage)
        {
            t.push(format!("  Équilibre : {}", equilibre.decrire()));
        }
        t.push(format!("  Résultat : {}", self.resultat.decrire()));
        self.tableau(&mut t);

        t.push(String::new());
        t.push("== DÉROULÉ ==".to_owned());
        if self.etapes.is_empty() {
            t.push("  Aucune mesure terminée.".to_owned());
        }
        for e in &self.etapes {
            let verdict = e.verdict.texte();
            let verdict = if verdict.is_empty() {
                String::new()
            } else {
                format!(" → {verdict}")
            };
            t.push(format!(
                "  {}  {} · {}{verdict}",
                heure(e.le),
                e.libelle,
                e.reglage.decrire()
            ));
            if !e.detail.is_empty() {
                t.push(format!("         {}", e.detail));
            }
        }
        if let Some(c) = self
            .resultat_controle
            .as_ref()
            .filter(|c| c.executions_calcul > 0 || c.passes > 0)
        {
            t.push(String::new());
            t.push("== CONTRÔLES DU RÉSULTAT ==".to_owned());
            if c.executions_calcul > 0 {
                t.push(format!(
                    "  Calcul vérifié : {} exécutions à pleine puissance, {} écart(s)",
                    c.executions_calcul, c.ecarts_calcul
                ));
            }
            if c.passes > 0 {
                let debit = c
                    .bande_passante_lecture_mediane_go_s
                    .map_or_else(String::new, |d| format!(", lecture {d:.0} Go/s"));
                t.push(format!(
                    "  Mémoire vidéo : {} passes, {} mot(s) relu(s) faux{debit}",
                    c.passes, c.mots_faux
                ));
            }
        }
        t.push(String::new());
        t.push("== GARDE-FOUS ==".to_owned());
        t.push(if self.incidents.is_empty() {
            "  Aucun incident du pilote NVIDIA noté par Windows pendant l'assistant.".to_owned()
        } else {
            format!(
                "  Incidents du pilote pendant l'assistant : {}.",
                self.incidents_resumes()
            )
        });
        t.extend(self.notes.iter().map(|n| format!("  {n}")));
        t.push(String::new());
        t.join("\r\n")
    }
}
