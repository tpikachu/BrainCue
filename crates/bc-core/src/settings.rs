//! Settings (PLAN §3, one page): stored as one JSON row, read back on start.
//! Unknown or missing fields fall back to their defaults, so an older or newer
//! build never fails to start over its settings.

use crate::store::Store;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

const KEY: &str = "settings.v1";

/// The answer models offered (no reasoning effort on live answers; PLAN §2),
/// fastest first; the first is the default. GPT-4.1 mini left the list in M5:
/// OpenAI deprecated it (shutting down 2027-01-14).
pub const ANSWER_MODELS: &[(&str, &str)] = &[
    ("gpt-6-luna", "GPT-6 Luna · Fast"),
    ("gpt-6.1-terra", "GPT-6.1 Terra · Stronger"),
];

pub const LANGUAGES: &[&str] = &[
    "English",
    "Spanish",
    "French",
    "German",
    "Portuguese",
    "Italian",
    "Dutch",
    "Hindi",
    "Japanese",
    "Korean",
    "Chinese",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum ResponseLength {
    Short,
    Default,
    Detailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum AnswerStructure {
    Paragraphs,
    Bullets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum ScreenshotReplies {
    Quality,
    Faster,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum SpeechRecognition {
    OnDevice,
    Cloud,
}

/// Shortcuts: shown, edited and saved in M2; registered globally in M6.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct Shortcuts {
    pub toggle_bar: String,
    pub screenshot: String,
    pub recapture: String,
    pub answer_now: String,
    pub click_through: String,
    pub keep_on_top: String,
    pub pause: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            toggle_bar: "Ctrl+Shift+H".into(),
            screenshot: "Ctrl+Shift+U".into(),
            recapture: "F6".into(),
            answer_now: "Ctrl+Enter".into(),
            click_through: "Ctrl+Shift+X".into(),
            keep_on_top: "Ctrl+Shift+T".into(),
            pause: "Ctrl+Shift+P".into(),
        }
    }
}

impl Shortcuts {
    pub fn all(&self) -> [(&'static str, &str); 7] {
        [
            ("Hide or show BrainCue", &self.toggle_bar),
            ("Screenshot an area", &self.screenshot),
            ("Screenshot the same area again", &self.recapture),
            ("Answer what was just said, now", &self.answer_now),
            ("Click-through", &self.click_through),
            ("Keep on top", &self.keep_on_top),
            ("Pause", &self.pause),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub struct Settings {
    pub answer_model: String,
    pub response_length: ResponseLength,
    pub answer_structure: AnswerStructure,
    pub screenshot_replies: ScreenshotReplies,
    pub speech: SpeechRecognition,
    pub language: String,
    pub shortcuts: Shortcuts,
}

impl Default for Settings {
    /// As the design shows them.
    fn default() -> Self {
        Settings {
            answer_model: ANSWER_MODELS[0].0.into(),
            response_length: ResponseLength::Short,
            answer_structure: AnswerStructure::Bullets,
            screenshot_replies: ScreenshotReplies::Quality,
            speech: SpeechRecognition::OnDevice,
            language: "English".into(),
            shortcuts: Shortcuts::default(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !ANSWER_MODELS.iter().any(|(id, _)| *id == self.answer_model) {
            return Err(CoreError::Invalid(format!("Unknown model {}.", self.answer_model)));
        }
        if !LANGUAGES.contains(&self.language.as_str()) {
            return Err(CoreError::Invalid(format!("Unknown language {}.", self.language)));
        }
        let mut seen: Vec<String> = Vec::new();
        for (what, keys) in self.shortcuts.all() {
            let norm = normalize_shortcut(keys)
                .ok_or_else(|| CoreError::Invalid(format!("“{what}” needs a shortcut, like Ctrl+Shift+H.")))?;
            if seen.contains(&norm) {
                return Err(CoreError::Invalid(format!("{keys} is used twice.")));
            }
            seen.push(norm);
        }
        Ok(())
    }
}

/// "ctrl + shift + h" → "Ctrl+Shift+H". At least one key; a single key must
/// be a function key (F1–F24) so plain typing can't trigger it.
pub fn normalize_shortcut(s: &str) -> Option<String> {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let l = p.to_ascii_lowercase();
            match l.as_str() {
                "ctrl" | "control" => "Ctrl".to_string(),
                "shift" => "Shift".to_string(),
                "alt" => "Alt".to_string(),
                "win" | "super" | "meta" => "Win".to_string(),
                "enter" | "return" => "Enter".to_string(),
                "space" => "Space".to_string(),
                "esc" | "escape" => "Esc".to_string(),
                _ if l.len() == 1 => l.to_ascii_uppercase(),
                _ if l.starts_with('f') && l[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => {
                    l.to_ascii_uppercase()
                }
                _ => p.to_string(),
            }
        })
        .collect();
    let (mods, keys): (Vec<&String>, Vec<&String>) = parts
        .iter()
        .partition(|p| matches!(p.as_str(), "Ctrl" | "Shift" | "Alt" | "Win"));
    if keys.len() != 1 {
        return None;
    }
    let key = keys[0];
    let is_fn = key.starts_with('F') && key.len() > 1 && key[1..].chars().all(|c| c.is_ascii_digit());
    if mods.is_empty() && !is_fn {
        return None;
    }
    let order = ["Ctrl", "Alt", "Shift", "Win"];
    let mut out: Vec<&str> = order
        .iter()
        .copied()
        .filter(|m| mods.iter().any(|x| x.as_str() == *m))
        .collect();
    out.push(key);
    Some(out.join("+"))
}

pub fn load(store: &Store) -> Result<Settings> {
    let mut s: Settings = store
        .get_setting(KEY)?
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default();
    // A model that left the list (deprecated) falls back to the default.
    if !ANSWER_MODELS.iter().any(|(id, _)| *id == s.answer_model) {
        s.answer_model = ANSWER_MODELS[0].0.into();
    }
    Ok(s)
}

/// Validates, normalizes the shortcuts, stores, and returns what was stored.
pub fn save(store: &Store, mut s: Settings) -> Result<Settings> {
    for f in [
        &mut s.shortcuts.toggle_bar,
        &mut s.shortcuts.screenshot,
        &mut s.shortcuts.recapture,
        &mut s.shortcuts.answer_now,
        &mut s.shortcuts.click_through,
        &mut s.shortcuts.keep_on_top,
        &mut s.shortcuts.pause,
    ] {
        if let Some(n) = normalize_shortcut(f) {
            *f = n;
        }
    }
    s.validate()?;
    let j = serde_json::to_string(&s).map_err(|e| CoreError::Invalid(e.to_string()))?;
    store.set_setting(KEY, &j)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_design_and_every_field_round_trips() {
        let s = Store::memory().unwrap();
        let d = load(&s).unwrap();
        assert_eq!(d, Settings::default());
        assert_eq!(d.response_length, ResponseLength::Short);
        assert_eq!(d.answer_structure, AnswerStructure::Bullets);
        let changed = Settings {
            answer_model: "gpt-6.1-terra".into(),
            response_length: ResponseLength::Detailed,
            answer_structure: AnswerStructure::Paragraphs,
            screenshot_replies: ScreenshotReplies::Faster,
            speech: SpeechRecognition::Cloud,
            language: "German".into(),
            shortcuts: Shortcuts {
                toggle_bar: "alt + b".into(),
                ..Shortcuts::default()
            },
        };
        let saved = save(&s, changed.clone()).unwrap();
        assert_eq!(saved.shortcuts.toggle_bar, "Alt+B");
        assert_eq!(load(&s).unwrap(), saved);
    }

    #[test]
    fn settings_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("bc-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("braincue.db");
        let changed = Settings {
            language: "Japanese".into(),
            response_length: ResponseLength::Default,
            shortcuts: Shortcuts {
                screenshot: "F7".into(),
                ..Shortcuts::default()
            },
            ..Settings::default()
        };
        {
            let s = Store::open(&path).unwrap();
            save(&s, changed.clone()).unwrap();
        }
        let reopened = Store::open(&path).unwrap();
        assert_eq!(load(&reopened).unwrap(), changed);
        drop(reopened);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_settings_file_from_another_build_still_loads() {
        let s = Store::memory().unwrap();
        s.set_setting(
            KEY,
            r#"{"language":"French","future_field":1,"shortcuts":{"pause":"F9"}}"#,
        )
        .unwrap();
        let l = load(&s).unwrap();
        assert_eq!(l.language, "French");
        assert_eq!(l.shortcuts.pause, "F9");
        assert_eq!(l.shortcuts.toggle_bar, "Ctrl+Shift+H");
        s.set_setting(KEY, r#"{"answer_model":"gpt-4.1-mini"}"#).unwrap();
        assert_eq!(
            load(&s).unwrap().answer_model,
            "gpt-6-luna",
            "a deprecated model falls back"
        );
        s.set_setting(KEY, "not json").unwrap();
        assert_eq!(load(&s).unwrap(), Settings::default());
    }

    #[test]
    fn bad_values_are_refused() {
        let s = Store::memory().unwrap();
        let bad = |f: fn(&mut Settings)| {
            let mut x = Settings::default();
            f(&mut x);
            save(&s, x)
        };
        assert!(bad(|x| x.answer_model = "gpt-6.2-sol".into()).is_err());
        assert!(bad(|x| x.language = "Klingon".into()).is_err());
        assert!(bad(|x| x.shortcuts.pause = "".into()).is_err());
        assert!(bad(|x| x.shortcuts.pause = "H".into()).is_err());
        assert!(bad(|x| x.shortcuts.pause = "ctrl+shift+h".into()).is_err());
        assert_eq!(load(&s).unwrap(), Settings::default());
    }

    #[test]
    fn shortcut_normalization() {
        assert_eq!(normalize_shortcut("shift+ctrl+u").as_deref(), Some("Ctrl+Shift+U"));
        assert_eq!(normalize_shortcut("f6").as_deref(), Some("F6"));
        assert_eq!(normalize_shortcut("Ctrl+Return").as_deref(), Some("Ctrl+Enter"));
        assert_eq!(normalize_shortcut("a"), None);
        assert_eq!(normalize_shortcut("Ctrl+Shift"), None);
        assert_eq!(normalize_shortcut("Ctrl+A+B"), None);
    }
}
