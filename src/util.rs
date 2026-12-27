//! Petits utilitaires partagés.

use std::path::PathBuf;
use std::sync::Mutex;

use crate::config::Language;

/// Choisit la chaîne française ou anglaise selon la langue de l'interface.
#[inline]
pub fn pick(lang: Language, fr: &'static str, en: &'static str) -> &'static str {
    match lang {
        Language::Fr => fr,
        Language::En => en,
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Interpolation exponentielle stable en fonction du temps.
#[inline]
pub fn approach(current: f32, target: f32, speed: f32, dt: f32) -> f32 {
    let k = 1.0 - (-speed * dt).exp();
    current + (target - current) * k
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_log_path(p: PathBuf) {
    if let Ok(mut g) = LOG_PATH.lock() {
        *g = Some(p);
    }
}

pub fn log(msg: &str) {
    if cfg!(debug_assertions) {
        eprintln!("[rustdock] {msg}");
    }
    if let Ok(g) = LOG_PATH.lock() {
        if let Some(p) = g.as_ref() {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "[rustdock] {msg}");
            }
        }
    }
}
