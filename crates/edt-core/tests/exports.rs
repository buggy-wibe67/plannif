//! Exports CSV et HTML (V2.2).

use edt_core::defaults::demo_rooms_project;
use edt_core::export::{timetable_csv, timetable_html, ExportView, ExportWeeks};
use edt_core::model::*;

fn sample() -> Project {
    let mut p = demo_rooms_project("x".into());
    p.name = "Collège <script>alert(1)</script> \"Les Pins\"".into();
    p.classes[0].name = "6A;bis".into();
    let c = p.classes[0].id;
    let fra = p.subjects.iter().find(|s| s.short_name == "FRA").unwrap().id;
    let math = p.subjects.iter().find(|s| s.short_name == "MATH").unwrap().id;
    let room = p.rooms[0].id;
    let mk = |id, subject_id, day, start, weeks, room_id| Lesson {
        id,
        class_id: c,
        subject_id,
        day,
        start,
        duration: 60,
        weeks,
        locked: false,
        room_id,
        room_fixed: false,
        group_id: None,
        align_id: None,
    };
    p.lessons = vec![mk(900, fra, 0, 8 * 60, WeekPattern::Both, Some(room)), mk(901, math, 1, 9 * 60, WeekPattern::Odd, None)];
    p
}

#[test]
fn csv_utf8_et_echappement() {
    let csv = timetable_csv(&sample());
    assert!(csv.starts_with('\u{feff}'));
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines[0], "Classe;Professeur;Salle;Jour;Début;Fin;Matière;Occurrence;Public;Groupe;Alignement");
    assert_eq!(lines.len(), 3);
    assert!(lines[1].starts_with("\"6A;bis\";"), "{}", lines[1]);
    assert!(lines[1].contains(";Salle 1;Lundi;08h00;09h00;Français;toutes les semaines"), "{}", lines[1]);
    assert!(lines[2].contains(";;Mardi;09h00;10h00;Mathématiques;semaine impaire"), "salle vide : {}", lines[2]);
}

#[test]
fn html_autonome_et_echappe() {
    let p = sample();
    let html = timetable_html(&p, ExportView::Class, ExportWeeks::Both, "02/12/2026 15:00");
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(!html.contains("<script>"), "données utilisateur échappées");
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &quot;Les Pins&quot;"));
    assert!(html.contains("6A;bis"));
    assert!(html.contains("exporté le 02/12/2026 15:00"));
    assert!(html.contains("FRA — Français"), "légende");
    // Une grille par classe et par semaine ; aucune ressource externe.
    assert_eq!(html.matches("<section class=\"sheet\">").count(), 2 * p.classes.len());
    assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("<link"));
    let odd = timetable_html(&p, ExportView::Class, ExportWeeks::Even, "");
    assert!(!odd.contains("Mathématiques") || !odd.contains("MATH</strong>"), "le cours impair n'apparaît pas en semaine paire");
    let rooms = timetable_html(&p, ExportView::Room, ExportWeeks::Even, "");
    assert_eq!(rooms.matches("<section class=\"sheet\">").count(), p.rooms.len());
    assert!(rooms.contains("Salle Salle 1"));
    let teachers = timetable_html(&p, ExportView::Teacher, ExportWeeks::Odd, "");
    assert_eq!(teachers.matches("<section class=\"sheet\">").count(), p.teachers.len());
}
