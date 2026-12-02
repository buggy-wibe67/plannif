//! Exports des emplois du temps (V2.2) : CSV et page HTML autonome imprimable.
//!
//! - **CSV** : UTF-8 avec BOM (ouverture directe dans un tableur), séparateur `;`,
//!   champs entre guillemets si nécessaire (guillemets doublés). Une ligne par cours —
//!   un cours commun à plusieurs classes n'apparaît qu'une fois : classe(s) d'origine,
//!   professeur, salle, jour, début, fin, matière, occurrence, public (classe entière
//!   ou groupe), groupe, alignement (V2.3).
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
    /// Une grille par groupe (V2.3).
    Group,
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

/// CSV de tous les cours (tri : classe, jour, début). Un cours commun à plusieurs
/// classes n'apparaît qu'une fois, avec toutes ses classes d'origine.
pub fn timetable_csv(p: &Project) -> String {
    let mut out = String::from("\u{feff}Classe;Professeur;Salle;Jour;Début;Fin;Matière;Occurrence;Public;Groupe;Alignement\r\n");
    let mut lessons: Vec<&Lesson> = p.lessons.iter().collect();
    let class_pos = |id: u32| p.classes.iter().position(|c| c.id == id).unwrap_or(usize::MAX);
    lessons.sort_by_key(|l| (class_pos(l.class_id), l.day, l.start, l.group_id.is_some(), l.id));
    for l in lessons {
        let classes: Vec<String> = p.lesson_classes(l).iter().filter_map(|&c| p.class(c)).map(|c| c.name.clone()).collect();
        let teacher = p.lesson_teacher(l).and_then(|t| p.teacher(t)).map(|t| t.name.as_str()).unwrap_or("");
        let room = l.room_id.and_then(|r| p.room(r)).map(|r| r.name.as_str()).unwrap_or("");
        let subject = p.subject(l.subject_id).map(|s| s.name.as_str()).unwrap_or("");
        let group = l.group_id.and_then(|g| p.group(g)).map(|g| g.name.as_str()).unwrap_or("");
        let align = l.align_id.and_then(|a| p.alignment(a)).map(|a| a.name.as_str()).unwrap_or("");
        let fields = [
            classes.join(", "),
            teacher.to_string(),
            room.to_string(),
            capitalize(day_name(l.day)),
            fmt_time(l.start),
            fmt_time(l.end()),
            subject.to_string(),
            occurrence(l.weeks).to_string(),
            if l.group_id.is_some() { "groupe".to_string() } else { "classe entière".to_string() },
            group.to_string(),
            align.to_string(),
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
                subtitle: {
                    let mut parts: Vec<String> = c.headcount.map(|n| format!("{n} élèves")).into_iter().collect();
                    if p.is_divided(c.id) {
                        parts.push(format!(
                            "populations : {}",
                            p.class_pops(c.id).iter().map(|&k| p.pop_name(k)).collect::<Vec<_>>().join(", ")
                        ));
                    }
                    parts.join(" · ")
                },
                // Cours de la classe entière et de ses groupes (y compris communs).
                lessons: p.lessons_touching_class(c.id).into_iter().cloned().collect(),
            })
            .collect(),
        ExportView::Group => p
            .groups
            .iter()
            .map(|g| Entity {
                title: format!("Groupe {}", g.name),
                subtitle: {
                    let a = Audience::Group(g.id);
                    let pops = p.audience_pops(a);
                    let mut parts = vec![format!("élèves : {}", pops.iter().map(|&k| p.pop_name(k)).collect::<Vec<_>>().join(", "))];
                    if let Some(n) = p.audience_headcount(a) {
                        parts.push(format!("{n} élèves"));
                    }
                    parts.join(" · ")
                },
                // Cours suivis par au moins un élève du groupe.
                lessons: {
                    let pops = p.audience_pops(Audience::Group(g.id));
                    p.lessons.iter().filter(|l| p.lesson_pops(l).iter().any(|k| pops.contains(k))).cloned().collect()
                },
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
    let audience = match l.group_id.and_then(|g| p.group(g)) {
        Some(g) => g.name.clone(),
        None => p.class(l.class_id).map(|c| c.name.clone()).unwrap_or_default(),
    };
    let group = l.group_id.and_then(|g| p.group(g)).map(|g| g.name.clone()).unwrap_or_default();
    let teacher = p.lesson_teacher(l).and_then(|t| p.teacher(t)).map(|t| t.short_name.clone()).unwrap_or_default();
    let room = l.room_id.and_then(|r| p.room(r)).map(|r| r.short_name.clone()).unwrap_or_default();
    let details: Vec<String> = match view {
        ExportView::Class | ExportView::Group => vec![group, teacher, room],
        ExportView::Teacher => vec![audience, room],
        ExportView::Room => vec![audience, teacher],
    };
    let details: Vec<String> = details.into_iter().filter(|s| !s.is_empty()).map(|s| escape_html(&s)).collect();
    let align =
        l.align_id.and_then(|a| p.alignment(a)).map(|a| format!("<span class=\"a\">⇄ {}</span>", escape_html(&a.name))).unwrap_or_default();
    format!(
        "<strong>{}</strong><span>{}</span><span class=\"t\">{}–{}</span>{align}",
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
    // V2.3 : les cours qui se superposent dans le temps (groupes en parallèle, séances
    // alignées) forment un bloc affiché dans une seule case ; un vrai conflit (élèves,
    // professeur ou salle communs) est signalé.
    let blocks: Vec<Vec<(Minutes, Minutes, Vec<&Lesson>)>> = days
        .iter()
        .map(|d| {
            let mut ls: Vec<&Lesson> = lessons.iter().filter(|l| l.day == d.day && l.weeks.includes(week)).collect();
            ls.sort_by_key(|l| (l.start, l.group_id.and_then(|g| p.groups.iter().position(|x| x.id == g)), l.id));
            let mut out: Vec<(Minutes, Minutes, Vec<&Lesson>)> = vec![];
            for l in ls {
                match out.last_mut() {
                    Some(b) if l.start < b.1 => {
                        b.1 = b.1.max(l.end());
                        b.2.push(l);
                    }
                    _ => out.push((l.start, l.end(), vec![l])),
                }
            }
            out
        })
        .collect();
    let conflict = |b: &[&Lesson]| -> bool {
        b.iter().enumerate().any(|(i, a)| {
            b[i + 1..].iter().any(|c| {
                a.overlaps_in_time(c)
                    && (p.lesson_pops(a).iter().any(|k| p.lesson_pops(c).contains(k))
                        || (a.room_id.is_some() && a.room_id == c.room_id)
                        || (p.lesson_teacher(a).is_some() && p.lesson_teacher(a) == p.lesson_teacher(c)))
            })
        })
    };
    let mut covered: Vec<Vec<bool>> = vec![vec![false; rows.len()]; days.len()];
    for (ri, &t) in rows.iter().enumerate() {
        html.push_str(&format!("<tr><th class=\"time\">{}</th>", if t % 60 == 0 { fmt_time(t) } else { String::new() }));
        for (di, d) in days.iter().enumerate() {
            if covered[di][ri] {
                continue;
            }
            if let Some((bs, be, b)) = blocks[di].iter().find(|b| b.0 == t) {
                let span = ((be - bs) / step).max(1) as usize;
                for row in covered[di].iter_mut().skip(ri).take(span) {
                    *row = true;
                }
                let extra = if conflict(b) { " conflict" } else { "" };
                if b.len() == 1 {
                    let l = b[0];
                    let color = p.subject(l.subject_id).map(|x| safe_color(&x.color)).unwrap_or("#cccccc");
                    html.push_str(&format!(
                        "<td class=\"lesson{extra}\" rowspan=\"{span}\" style=\"background:{color};color:{}\">{}</td>",
                        text_color(color),
                        cell_text(p, l, view)
                    ));
                } else {
                    html.push_str(&format!("<td class=\"lesson multi{extra}\" rowspan=\"{span}\"><div class=\"par\">"));
                    for l in b {
                        let color = p.subject(l.subject_id).map(|x| safe_color(&x.color)).unwrap_or("#cccccc");
                        html.push_str(&format!(
                            "<div style=\"background:{color};color:{}\">{}</div>",
                            text_color(color),
                            cell_text(p, l, view)
                        ));
                    }
                    html.push_str("</div></td>");
                }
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
        ExportView::Group => "groupes",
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
td.multi{padding:0}
td.multi .par{display:flex;gap:1px;height:100%}
td.multi .par>div{flex:1;padding:0 2px;border-left:1px solid #555;-webkit-print-color-adjust:exact;print-color-adjust:exact}
td.lesson .a{font-size:9px;font-style:italic}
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
