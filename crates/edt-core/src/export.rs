//! Exports des emplois du temps (V2.2) : CSV et page HTML autonome imprimable.
//!
//! - **CSV** : UTF-8 avec BOM (ouverture directe dans un tableur), séparateur `;`,
//!   champs entre guillemets si nécessaire (guillemets doublés). Une ligne par cours :
//!   classe, professeur, salle, jour, début, fin, matière, occurrence.
//! - **HTML** : une page sans dépendance (styles intégrés, aucune ressource externe),
//!   une grille par classe, professeur ou salle, pour la semaine paire, impaire ou les
//!   deux ; titre, établissement, légende, date d'export ; mise en page adaptée à
//!   l'impression (une grille par page). Toutes les données saisies sont échappées.

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::time::{day_name, fmt_time, Minutes};

/// Vue exportée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportView {
    Class,
    Teacher,
    Room,
}

/// Semaines exportées.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportWeeks {
    Even,
    Odd,
    Both,
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r', ',']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn occurrence(w: WeekPattern) -> &'static str {
    match w {
        WeekPattern::Both => "toutes les semaines",
        WeekPattern::Even => "semaine paire",
        WeekPattern::Odd => "semaine impaire",
    }
}

/// CSV de tous les cours (tri : classe, jour, début).
pub fn timetable_csv(p: &Project) -> String {
    let mut out = String::from("\u{feff}Classe;Professeur;Salle;Jour;Début;Fin;Matière;Occurrence\r\n");
    let mut lessons: Vec<&Lesson> = p.lessons.iter().collect();
    let class_pos = |id: u32| p.classes.iter().position(|c| c.id == id).unwrap_or(usize::MAX);
    lessons.sort_by_key(|l| (class_pos(l.class_id), l.day, l.start, l.id));
    for l in lessons {
        let class = p.class(l.class_id).map(|c| c.name.as_str()).unwrap_or("");
        let teacher = p.lesson_teacher(l).and_then(|t| p.teacher(t)).map(|t| t.name.as_str()).unwrap_or("");
        let room = l.room_id.and_then(|r| p.room(r)).map(|r| r.name.as_str()).unwrap_or("");
        let subject = p.subject(l.subject_id).map(|s| s.name.as_str()).unwrap_or("");
        let fields = [
            class.to_string(),
            teacher.to_string(),
            room.to_string(),
            capitalize(day_name(l.day)),
            fmt_time(l.start),
            fmt_time(l.end()),
            subject.to_string(),
            occurrence(l.weeks).to_string(),
        ];
        out.push_str(&fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    out
}

/// Échappement HTML (texte et attributs).
pub fn escape_html(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// Couleur sûre pour un attribut de style (#rrggbb uniquement).
fn safe_color(c: &str) -> &str {
    if c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()) {
        c
    } else {
        "#cccccc"
    }
}

fn text_color(bg: &str) -> &'static str {
    let h = |i: usize| u8::from_str_radix(&bg[i..i + 2], 16).unwrap_or(200) as u32;
    if bg.len() == 7 && (h(1) * 299 + h(3) * 587 + h(5) * 114) / 1000 < 140 {
        "#ffffff"
    } else {
        "#1a1a1a"
    }
}

struct Entity {
    title: String,
    subtitle: String,
    lessons: Vec<Lesson>,
}

fn entities(p: &Project, view: ExportView) -> Vec<Entity> {
    match view {
        ExportView::Class => p
            .classes
            .iter()
            .map(|c| Entity {
                title: format!("Classe {}", c.name),
                subtitle: c.headcount.map(|n| format!("{n} élèves")).unwrap_or_default(),
                lessons: p.lessons.iter().filter(|l| l.class_id == c.id).cloned().collect(),
            })
            .collect(),
        ExportView::Teacher => p
            .teachers
            .iter()
            .map(|t| Entity {
                title: t.name.clone(),
                subtitle: t.short_name.clone(),
                lessons: p.lessons.iter().filter(|l| p.lesson_teacher(l) == Some(t.id)).cloned().collect(),
            })
            .collect(),
        ExportView::Room => p
            .rooms
            .iter()
            .map(|r| Entity {
                title: format!("Salle {}", r.name),
                subtitle: format!(
                    "{} · {}{}",
                    r.kind.label(),
                    r.capacity.map(|c| format!("{c} places")).unwrap_or_else(|| "capacité inconnue".into()),
                    if r.active { "" } else { " · désactivée" }
                ),
                lessons: p.lessons.iter().filter(|l| l.room_id == Some(r.id)).cloned().collect(),
            })
            .collect(),
    }
}

fn cell_text(p: &Project, l: &Lesson, view: ExportView) -> String {
    let subject = p.subject(l.subject_id).map(|s| s.short_name.as_str()).unwrap_or("?");
    let class = p.class(l.class_id).map(|c| c.name.as_str()).unwrap_or("");
    let teacher = p.lesson_teacher(l).and_then(|t| p.teacher(t)).map(|t| t.short_name.as_str()).unwrap_or("");
    let room = l.room_id.and_then(|r| p.room(r)).map(|r| r.short_name.as_str()).unwrap_or("");
    let details: Vec<&str> = match view {
        ExportView::Class => vec![teacher, room],
        ExportView::Teacher => vec![class, room],
        ExportView::Room => vec![class, teacher],
    };
    let details: Vec<String> = details.into_iter().filter(|s| !s.is_empty()).map(escape_html).collect();
    format!(
        "<strong>{}</strong><span>{}</span><span class=\"t\">{}–{}</span>",
        escape_html(subject),
        details.join(" · "),
        fmt_time(l.start),
        fmt_time(l.end())
    )
}

fn grid(p: &Project, lessons: &[Lesson], week: Week, view: ExportView) -> String {
    let s = &p.settings;
    let step = s.grid_step.max(1);
    let days: Vec<&DayConfig> = s.enabled_days().collect();
    let start = days.iter().map(|d| d.start).min().unwrap_or(8 * 60);
    let end = days.iter().map(|d| d.end).max().unwrap_or(17 * 60);
    let rows: Vec<Minutes> = (start..end).step_by(step as usize).collect();
    let mut html = String::from("<table class=\"grid\"><thead><tr><th class=\"time\"></th>");
    for d in &days {
        html.push_str(&format!("<th>{}</th>", capitalize(day_name(d.day))));
    }
    html.push_str("</tr></thead><tbody>");
    // Cellules déjà couvertes par un cours (rowspan).
    let mut covered: Vec<Vec<bool>> = vec![vec![false; rows.len()]; days.len()];
    for (ri, &t) in rows.iter().enumerate() {
        html.push_str(&format!("<tr><th class=\"time\">{}</th>", if t % 60 == 0 { fmt_time(t) } else { String::new() }));
        for (di, d) in days.iter().enumerate() {
            if covered[di][ri] {
                continue;
            }
            let here: Vec<&Lesson> = lessons.iter().filter(|l| l.day == d.day && l.weeks.includes(week) && l.start == t).collect();
            if let Some(l) = here.first() {
                let span = (l.duration / step).max(1) as usize;
                for k in ri..(ri + span).min(rows.len()) {
                    covered[di][k] = true;
                }
                let color = p.subject(l.subject_id).map(|x| safe_color(&x.color)).unwrap_or("#cccccc");
                let extra = if here.len() > 1 { " conflict" } else { "" };
                html.push_str(&format!(
                    "<td class=\"lesson{extra}\" rowspan=\"{span}\" style=\"background:{color};color:{}\">{}</td>",
                    text_color(color),
                    cell_text(p, l, view)
                ));
            } else if lessons.iter().any(|l| l.day == d.day && l.weeks.includes(week) && l.start < t && t < l.end()) {
                // Chevauchement (planning invalide) : case occupée par un autre cours.
                html.push_str("<td class=\"busy\"></td>");
            } else {
                let closed = !d.slot_open(t, step);
                html.push_str(if closed { "<td class=\"closed\"></td>" } else { "<td></td>" });
            }
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    html
}

/// Page HTML autonome imprimable.
pub fn timetable_html(p: &Project, view: ExportView, weeks: ExportWeeks, exported_at: &str) -> String {
    let view_label = match view {
        ExportView::Class => "classes",
        ExportView::Teacher => "professeurs",
        ExportView::Room => "salles",
    };
    let weeks_list: Vec<Week> = match weeks {
        ExportWeeks::Even => vec![Week::Even],
        ExportWeeks::Odd => vec![Week::Odd],
        ExportWeeks::Both => vec![Week::Even, Week::Odd],
    };
    let mut html = String::new();
    html.push_str("<!DOCTYPE html><html lang=\"fr\"><head><meta charset=\"utf-8\">");
    html.push_str(&format!("<title>Emplois du temps ({}) — {}</title>", view_label, escape_html(&p.name)));
    html.push_str(
        "<style>
body{font-family:system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;color:#1a1a1a;margin:16px;}
header.doc{border-bottom:2px solid #333;margin-bottom:12px;padding-bottom:6px}
header.doc h1{font-size:20px;margin:0}
.meta{font-size:12px;color:#555}
section.sheet{page-break-after:always;break-after:page;margin-bottom:28px}
section.sheet:last-child{page-break-after:auto;break-after:auto}
section.sheet h2{font-size:16px;margin:0 0 2px}
.sub{font-size:12px;color:#555;margin-bottom:6px}
table.grid{border-collapse:collapse;width:100%;table-layout:fixed;font-size:10.5px}
table.grid th,table.grid td{border:1px solid #bbb;padding:0 2px;height:15px;vertical-align:top}
table.grid thead th{background:#eee;height:20px}
th.time{width:46px;font-weight:normal;color:#555;text-align:right;border-left:none}
td.closed{background:repeating-linear-gradient(45deg,#f2f2f2,#f2f2f2 3px,#e4e4e4 3px,#e4e4e4 6px)}
td.lesson{border:1px solid #555;-webkit-print-color-adjust:exact;print-color-adjust:exact}
td.lesson strong{display:block}
td.lesson span{display:block;font-size:9.5px}
td.lesson .t{opacity:.8}
td.conflict{outline:2px solid #c00}
.legend{display:flex;flex-wrap:wrap;gap:6px 14px;font-size:11px;margin:10px 0}
.legend i{display:inline-block;width:12px;height:12px;border:1px solid #555;vertical-align:middle;margin-right:4px;-webkit-print-color-adjust:exact;print-color-adjust:exact}
@page{size:A4 landscape;margin:10mm}
@media print{body{margin:0}.noprint{display:none}}
</style></head><body>",
    );
    html.push_str(&format!(
        "<header class=\"doc\"><h1>Emplois du temps — {}</h1><div class=\"meta\">{} · année {} · {} · exporté le {}</div></header>",
        view_label,
        escape_html(&p.name),
        escape_html(&p.school_year),
        match weeks {
            ExportWeeks::Even => "semaine paire",
            ExportWeeks::Odd => "semaine impaire",
            ExportWeeks::Both => "semaines paire et impaire",
        },
        escape_html(exported_at)
    ));
    html.push_str(
        "<p class=\"noprint meta\">Pour imprimer ou enregistrer en PDF : menu Imprimer du navigateur (Ctrl+P), orientation paysage.</p>",
    );
    // Légende des matières utilisées.
    html.push_str("<div class=\"legend\">");
    for s in p.subjects.iter().filter(|s| p.lessons.iter().any(|l| l.subject_id == s.id)) {
        html.push_str(&format!(
            "<span><i style=\"background:{}\"></i>{} — {}</span>",
            safe_color(&s.color),
            escape_html(&s.short_name),
            escape_html(&s.name)
        ));
    }
    html.push_str("<span><i style=\"background:#e8e8e8\"></i>créneau fermé</span></div>");
    let list = entities(p, view);
    if list.is_empty() {
        html.push_str("<p>Aucun élément à afficher.</p>");
    }
    for e in &list {
        for &w in &weeks_list {
            html.push_str("<section class=\"sheet\">");
            html.push_str(&format!(
                "<h2>{} — {}</h2><div class=\"sub\">{}{}{}</div>",
                escape_html(&e.title),
                w.label(),
                escape_html(&e.subtitle),
                if e.subtitle.is_empty() { "" } else { " · " },
                escape_html(&p.name)
            ));
            html.push_str(&grid(p, &e.lessons, w, view));
            html.push_str("</section>");
        }
    }
    html.push_str("</body></html>\n");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echappements() {
        assert_eq!(csv_field("6A"), "6A");
        assert_eq!(csv_field("a;b"), "\"a;b\"");
        assert_eq!(csv_field("dit \"x\""), "\"dit \"\"x\"\"\"");
        assert_eq!(escape_html("<b>&'\""), "&lt;b&gt;&amp;&#39;&quot;");
        assert_eq!(safe_color("red;background:url(x)"), "#cccccc");
        assert_eq!(safe_color("#a1B2c3"), "#a1B2c3");
    }
}
