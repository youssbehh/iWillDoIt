use chrono::{DateTime, Local, NaiveDate, NaiveTime, SecondsFormat, Utc};

use crate::error::{invalid, Result};

/// Horodatage UTC au format RFC 3339 (précision seconde).
pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn today_str() -> String {
    today().format("%Y-%m-%d").to_string()
}

pub fn parse_ts(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

/// Valide une date `AAAA-MM-JJ` (ou chaîne vide → None).
pub fn check_date(v: Option<String>) -> Result<Option<String>> {
    match v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => NaiveDate::parse_from_str(&s, "%Y-%m-%d")
            .map(|d| Some(d.format("%Y-%m-%d").to_string()))
            .map_err(|_| invalid(format!("date attendue au format AAAA-MM-JJ : « {s} »"))),
    }
}

/// Valide une heure `HH:MM` (ou chaîne vide → None).
pub fn check_time(v: Option<String>) -> Result<Option<String>> {
    match v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => NaiveTime::parse_from_str(&s, "%H:%M")
            .map(|t| Some(t.format("%H:%M").to_string()))
            .map_err(|_| invalid(format!("heure attendue au format HH:MM : « {s} »"))),
    }
}

/// Date + heure locales → horodatage UTC RFC 3339.
pub fn local_to_utc(date: &str, time: Option<&str>) -> Option<String> {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let t = time
        .and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok())
        .unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    let local = d.and_time(t).and_local_timezone(Local).earliest()?;
    Some(local.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// Affichage local court d'un horodatage UTC : `22/12/2026 14:05`.
pub fn display_ts(s: &str) -> String {
    parse_ts(s)
        .map(|d| d.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_else(|| s.to_string())
}

/// Affichage d'une date `AAAA-MM-JJ` en `JJ/MM/AAAA`.
pub fn display_date(s: &str) -> String {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|_| s.to_string())
}

/// Accepte `JJ/MM/AAAA`, `JJ/MM`, `AAAA-MM-JJ`, `aujourd'hui`, `demain`, `+N`.
pub fn parse_user_date(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    let today = today();
    let d = match s.as_str() {
        "aujourd'hui" | "auj" | "today" => Some(today),
        "demain" | "tomorrow" => today.succ_opt(),
        _ if s.starts_with('+') => s[1..]
            .parse::<i64>()
            .ok()
            .and_then(|n| today.checked_add_signed(chrono::Duration::days(n))),
        _ => NaiveDate::parse_from_str(&s, "%Y-%m-%d")
            .or_else(|_| NaiveDate::parse_from_str(&s, "%d/%m/%Y"))
            .ok()
            .or_else(|| {
                let full = format!("{s}/{}", chrono::Datelike::year(&today));
                NaiveDate::parse_from_str(&full, "%d/%m/%Y").ok()
            }),
    };
    d.map(|d| d.format("%Y-%m-%d").to_string())
}

pub fn format_duration(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h} h {m:02}")
    } else {
        format!("{m} min")
    }
}
