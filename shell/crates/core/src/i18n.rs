//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static SPANISH: AtomicBool = AtomicBool::new(false);

pub fn set_spanish(on: bool) {
    SPANISH.store(on, Ordering::Relaxed);
}
pub fn spanish() -> bool {
    SPANISH.load(Ordering::Relaxed)
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| include_str!("es.txt").lines().filter_map(|l| l.split_once(" = ")).collect())
}

pub fn tr(en: &'static str) -> &'static str {
    if spanish() {
        table().get(en).copied().unwrap_or(en)
    } else {
        en
    }
}
pub fn known(en: &str) -> bool {
    table().contains_key(en)
}

/// `n` of something: `plural(5, "app", "apps", ["aplicación", "aplicaciones"])`.
pub fn plural(n: u64, one: &str, many: &str, es: [&str; 2]) -> String {
    let [one, many] = if spanish() { es } else { [one, many] };
    format!("{n} {}", if n == 1 { one } else { many })
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_ES: [&str; 12] = ["Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio", "Agosto", "Septiembre", "Octubre", "Noviembre", "Diciembre"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_ES: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const SHORT_ES: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

pub fn weekday(w: usize) -> &'static str {
    if spanish() {
        DAYS_ES[w % 7]
    } else {
        DAYS[w % 7]
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    if spanish() {
        SHORT_ES[w % 7]
    } else {
        &DAYS[w % 7][..3]
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    if spanish() {
        MONTHS_ES[i]
    } else {
        MONTHS[i]
    }
}
/// Spanish names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `jueves, 24 de diciembre`.
pub fn long_date(d: crate::date::Date) -> String {
    if spanish() {
        format!("{}, {} de {}", weekday(d.weekday()), d.d, month(d.m).to_lowercase())
    } else {
        format!("{}, {} {}", weekday(d.weekday()), month(d.m), d.d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let f = |n| plural(n, "file", "files", ["archivo", "archivos"]);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        set_spanish(true);
        assert_eq!([f(1), f(3)], ["1 archivo", "3 archivos"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "jueves, 24 de diciembre");
        set_spanish(false);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
}
