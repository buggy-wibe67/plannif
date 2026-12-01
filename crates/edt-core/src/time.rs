//! Utilitaires de temps : toutes les heures sont des minutes depuis minuit,
//! toutes les durées sont des minutes entières.

/// Minutes depuis minuit (heure) ou durée en minutes.
pub type Minutes = u32;

/// Formate une heure : 630 -> "10h30", 480 -> "08h00".
pub fn fmt_time(t: Minutes) -> String {
    format!("{:02}h{:02}", t / 60, t % 60)
}

/// Formate une durée : 270 -> "4h30", 60 -> "1h", 30 -> "30 min", 0 -> "0h".
pub fn fmt_duration(d: Minutes) -> String {
    let h = d / 60;
    let m = d % 60;
    match (h, m) {
        (0, 0) => "0h".to_string(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

/// Formate une plage horaire : "10h00–11h30".
pub fn fmt_range(start: Minutes, end: Minutes) -> String {
    format!("{}–{}", fmt_time(start), fmt_time(end))
}

/// Libellé français d'un jour (0 = lundi).
pub fn day_name(day: u8) -> &'static str {
    match day {
        0 => "lundi",
        1 => "mardi",
        2 => "mercredi",
        3 => "jeudi",
        4 => "vendredi",
        5 => "samedi",
        6 => "dimanche",
        _ => "jour inconnu",
    }
}

/// Indique si deux intervalles semi-ouverts [a0, a1) et [b0, b1) se chevauchent.
pub fn overlaps(a0: Minutes, a1: Minutes, b0: Minutes, b1: Minutes) -> bool {
    a0 < b1 && b0 < a1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(fmt_time(480), "08h00");
        assert_eq!(fmt_time(690), "11h30");
        assert_eq!(fmt_duration(270), "4h30");
        assert_eq!(fmt_duration(60), "1h");
        assert_eq!(fmt_duration(30), "30 min");
        assert_eq!(fmt_range(600, 690), "10h00–11h30");
        assert!(overlaps(600, 660, 630, 690));
        assert!(!overlaps(600, 660, 660, 720));
    }
}
