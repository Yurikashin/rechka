//! Optional, local observation of a single pasted range. No field contents
//! enter settings or logs. Only the pair the user clicked is persisted.
use super::RECORDING_SESSION;
use crate::settings::{get_settings, write_settings, Replacement};
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Emitter};

static STOPPED: AtomicU64 = AtomicU64::new(u64::MAX);

pub(crate) fn stop_learning() {
    STOPPED.store(RECORDING_SESSION.load(Ordering::SeqCst), Ordering::SeqCst);
}

extern "C" fn active(session: u64) -> bool {
    session == RECORDING_SESSION.load(Ordering::SeqCst) && session != STOPPED.load(Ordering::SeqCst)
}

type IsActive = extern "C" fn(u64) -> bool;
unsafe extern "C" {
    fn rechka_observe_edit(input: *const c_char, session: u64, active: IsActive) -> *mut c_char;
    fn rechka_confirm_edit(
        pair: *const c_char,
        russian: bool,
        session: u64,
        active: IsActive,
    ) -> bool;
}

fn sounds(s: &str) -> String {
    s.replace('x', "ks")
        .chars()
        .filter_map(|c| {
            Some(match c {
                'к' | 'г' | 'g' | 'c' | 'q' | 'k' => 'k',
                'д' | 'т' | 'd' | 't' => 't',
                'в' | 'ф' | 'v' | 'f' => 'f',
                'з' | 'с' | 's' | 'z' => 's',
                'б' | 'п' | 'b' | 'p' => 'p',
                'х' | 'h' => 'h',
                'м' | 'm' => 'm',
                'н' | 'n' => 'n',
                'р' | 'r' => 'r',
                'л' | 'l' => 'l',
                'ж' | 'ш' | 'ч' | 'j' => 'j',
                _ => return None,
            })
        })
        .collect()
}

fn correction(original: &str, edited: &str) -> Option<Replacement> {
    let mut before = original.split_whitespace();
    let mut after = edited.split_whitespace();
    let mut found = None;
    loop {
        let (left, right) = match (before.next(), after.next()) {
            (None, None) => return found,
            (Some(l), Some(r)) if l == r => continue,
            (Some(l), Some(r)) if found.is_none() => (l, r),
            _ => return None,
        };
        let punctuation = |c: char| ".,!?;:«»()\"".contains(c);
        let from = left.trim_matches(punctuation);
        let to = right.trim_matches(punctuation);
        if ![from, to]
            .iter()
            .all(|w| (3..=32).contains(&w.chars().count()) && w.chars().all(char::is_alphabetic))
            || left.replacen(from, to, 1) != right
            || from == to
        {
            return None;
        }
        let lower = from.to_lowercase();
        let other = to.to_lowercase();
        let cyrillic = |s: &str| s.chars().all(|c| matches!(c, 'а'..='я' | 'ё'));
        let latin = |s: &str| s.bytes().all(|c| c.is_ascii_alphabetic());
        let mixed = (cyrillic(&lower) && latin(&other)) || (latin(&lower) && cyrillic(&other));
        if mixed {
            // Avoid proposing unrelated translations. Compare consonants
            // across alphabets (e.g. Кетхаб/GitHub, кодекс/Codex).
            if sounds(&lower).len() < 2
                || lower.chars().count().abs_diff(other.chars().count()) > 3
                || strsim::normalized_levenshtein(&sounds(&lower), &sounds(&other)) < 0.6
            {
                return None;
            }
        } else if strsim::normalized_levenshtein(&lower, &other) < 0.6 {
            return None;
        }
        found = Some(Replacement {
            from: from.into(),
            to: to.into(),
        });
    }
}

fn available(pair: &Replacement, existing: &[Replacement]) -> bool {
    let source = pair.from.to_lowercase();
    let target = pair.to.to_lowercase();
    !existing.iter().any(|r| {
        let from = r.from.trim().to_lowercase();
        from == source || from == target || r.to.trim().to_lowercase() == source
    })
}

pub(super) fn observe(app: AppHandle, mut text: String, session: u64) {
    let _ = std::thread::Builder::new()
        .name("corrections".into())
        .spawn(move || {
            let settings = get_settings(&app);
            if !settings.learn_corrections || !active(session) {
                return;
            }
            if settings.append_trailing_space {
                text.push(' ');
            }
            let Ok(input) = CString::new(text.as_str()) else {
                return;
            };
            // Swift borrows input synchronously and returns either null or strdup.
            let ptr = unsafe { rechka_observe_edit(input.as_ptr(), session, active) };
            if ptr.is_null() {
                return;
            }
            let edited = unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned();
            unsafe { libc::free(ptr.cast()) };
            let Some(pair) = correction(&text, &edited) else {
                return;
            };
            if !active(session) || !available(&pair, &settings.replacements) {
                return;
            }
            let Ok(label) = CString::new(format!("{} → {}", pair.from, pair.to)) else {
                return;
            };
            let ru = settings.app_language.starts_with("ru");
            if !unsafe { rechka_confirm_edit(label.as_ptr(), ru, session, active) } {
                return;
            }
            let mut current = get_settings(&app);
            if active(session)
                && current.learn_corrections
                && available(&pair, &current.replacements)
            {
                current.replacements.push(pair);
                write_settings(&app, current);
                let _ = app.emit(
                    "settings-changed",
                    serde_json::json!({"setting":"replacements"}),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_changed_word_can_be_learned() {
        for (original, edited) in [
            ("Открой Кетхаб.", "Открой GitHub."),
            ("Версия сервиса", "Версия Сервиса"),
            ("Проверь пастеры", "Проверь пасторы"),
        ] {
            let pair = correction(original, edited).unwrap();
            assert!(available(&pair, &[]));
            assert_eq!(
                crate::rechka::apply_replacements(original, std::slice::from_ref(&pair)),
                edited
            );
            assert!(!available(&pair, &[pair.clone()]));
        }
    }
    #[test]
    fn ignore_unrelated_edits_and_identifiers() {
        for (original, edited) in [
            ("Тест", "Тест."),
            ("Тест", "Тест дописан"),
            ("Один два", "Раз три"),
            ("Кот", "Дом"),
            ("Слово", "Home"),
            ("abc123", "abc456"),
            ("a@b.ru", "a@c.ru"),
            ("Слово", "Слово"),
        ] {
            assert!(correction(original, edited).is_none());
        }
    }
}
