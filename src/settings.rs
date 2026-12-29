//! Lo que la persona eligió, en `%LOCALAPPDATA%\\Schnusky Installer\\settings.json`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::win;

const FILE: &str = "settings.json";

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    /// Dónde van los shaders; `None` es la carpeta de siempre.
    pub shaders: Option<PathBuf>,
    /// `None` es el idioma de Windows.
    pub lang: Option<Lang>,
}

impl Settings {
    pub fn load() -> Settings {
        let text = fs::read_to_string(win::local_data().join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn change(change: impl FnOnce(&mut Settings)) {
        let mut settings = Settings::load();
        change(&mut settings);
        let dir = win::local_data();
        if let Ok(text) = serde_json::to_string_pretty(&settings) {
            let _ = fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(FILE), text));
        }
    }
}
