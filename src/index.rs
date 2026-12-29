//! La lista de lo que se puede instalar (`index.json`, que una Action publica en la rama `data`).

use std::fs;

use serde::Deserialize;
use serde_json::Value;

use crate::i18n::Lang;
use crate::win;

const EMBEDDED: &str = include_str!("../data/index.json");
const URL: &str = "https://raw.githubusercontent.com/hjmeneses/schnusky-installer/data/index.json";
const RELEASES: &str = "https://github.com/hjmeneses/";
const SAVED: &str = "index.json";
const FILES: &str = "https://raw.githubusercontent.com/hjmeneses/";

#[derive(Clone)]
pub struct Index {
    pub generated: String,
    /// La última versión publicada de este programa.
    pub installer: Option<Installer>,
    pub items: Vec<Item>,
}

#[derive(Deserialize, Clone)]
pub struct Installer {
    pub version: String,
    pub page: String,
}

impl Installer {
    pub fn is_newer(&self) -> bool {
        version(&self.version) > version(env!("CARGO_PKG_VERSION"))
    }
}

#[derive(Deserialize, Clone)]
pub struct Item {
    /// El módulo o el pack: el nombre de su carpeta y cómo se le llama desde la consola.
    pub id: String,
    pub group: String,
    pub name: Text,
    pub about: Text,
    pub version: String,
    pub page: String,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Content {
    Plugin {
        #[serde(rename = "minObs")]
        min_obs: String,
        zip: Download,
    },
    Shaders {
        files: Vec<PackFile>,
    },
}

#[derive(Deserialize, Clone)]
pub struct Download {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize, Clone)]
pub struct PackFile {
    /// Dentro de la carpeta del pack, con `/`.
    pub path: String,
    #[serde(flatten)]
    pub download: Download,
}

#[derive(Deserialize, Clone)]
pub struct Text {
    es: String,
    en: String,
}

impl Item {
    pub fn is_plugin(&self) -> bool {
        matches!(self.content, Content::Plugin { .. })
    }

    pub fn size(&self) -> u64 {
        match &self.content {
            Content::Plugin { zip, .. } => zip.size,
            Content::Shaders { files } => files.iter().map(|f| f.download.size).sum(),
        }
    }

    fn valid(&self) -> bool {
        safe_id(&self.id)
            && match &self.content {
                Content::Plugin { zip, .. } => zip.valid(RELEASES),
                Content::Shaders { files } => {
                    !files.is_empty()
                        && files
                            .iter()
                            .all(|f| safe_path(&f.path) && f.download.valid(FILES))
                }
            }
    }
}

impl Download {
    fn valid(&self, from: &str) -> bool {
        self.url.starts_with(from) && self.sha256.len() == 64
    }
}

impl Text {
    pub fn get(&self, lang: Lang) -> &str {
        lang.t(&self.es, &self.en)
    }
}

/// El id acaba siendo una carpeta que se reemplaza y se quita: solo letras, números y guiones.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Un archivo de un pack: `tunel.shader`, `en/tunnel.shader`, `sounds/x.wav`. Nada ejecutable ni fuera de
/// su carpeta.
pub fn safe_path(path: &str) -> bool {
    let part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_alphanumeric())
            && !p.ends_with('.')
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    let name = path.rsplit('/').next().unwrap_or(path);
    let known = name == "LICENSE"
        || [".shader", ".lua", ".wav"]
            .iter()
            .any(|end| name.ends_with(end));
    known && path.split('/').count() <= 3 && path.split('/').all(part)
}

pub fn parse(text: &str) -> Result<Index, String> {
    #[derive(Deserialize)]
    struct Raw {
        schema: u32,
        generated: String,
        installer: Option<Installer>,
        items: Vec<Value>,
    }
    let raw: Raw = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if raw.schema != 1 {
        return Err(format!("schema {}", raw.schema));
    }
    let mut items = Vec::new();
    for value in raw.items {
        // Lo que agregue una lista futura no debe romper a esta versión del programa
        if !matches!(value["kind"].as_str(), Some("plugin" | "shaders")) {
            continue;
        }
        let item: Item = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if !item.valid() {
            return Err(format!("item {:?}", item.id));
        }
        items.push(item);
    }
    Ok(Index {
        generated: raw.generated,
        installer: raw.installer.filter(|i| i.page.starts_with(RELEASES)),
        items,
    })
}

pub fn embedded() -> Index {
    parse(EMBEDDED).expect("data/index.json")
}

/// La lista más nueva que ya está en esta computadora: la del programa o la última que se bajó.
pub fn stored() -> Index {
    let saved = fs::read_to_string(win::local_data().join(SAVED)).ok();
    let saved = saved.and_then(|text| parse(&text).ok());
    let own = embedded();
    match saved {
        Some(saved) if saved.generated > own.generated => saved,
        _ => own,
    }
}

/// La lista publicada, si es más nueva que `than`. Se guarda para cuando no haya red.
pub fn fetch(than: &str) -> Option<Index> {
    let bytes = crate::net::get(URL, 1 << 20, |_| {}).ok()?;
    let index = parse(std::str::from_utf8(&bytes).ok()?).ok()?;
    if index.generated.as_str() <= than {
        return None;
    }
    let dir = win::local_data();
    let _ = fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(SAVED), &bytes));
    Some(index)
}

/// "33.0.2" → [33, 0, 2]. Lo que no sea número cuenta como 0.
pub fn version(text: &str) -> Vec<u32> {
    let mut parts: Vec<u32> = text
        .trim_start_matches('v')
        .split('.')
        .map(|p| {
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().unwrap_or(0)
        })
        .collect();
    while parts.last() == Some(&0) {
        parts.pop(); // 1.2 y 1.2.0 son la misma
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_index_is_valid() {
        let index = embedded();
        let plugins = index.items.iter().filter(|i| i.is_plugin()).count();
        assert_eq!((plugins, index.items.len()), (21, 26));
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("v2.1") == version("2.1.0"));
        assert!(version("0.6.0") > version("0.5.0"));
    }

    #[test]
    fn unknown_kinds_are_skipped() {
        let text = r#"{"schema": 1, "generated": "x", "items": [{"kind": "theme", "id": 3}]}"#;
        assert!(parse(text).unwrap().items.is_empty());
    }

    #[test]
    fn packs_only_hold_shaders_scripts_and_sounds() {
        for good in ["a.shader", "en/a-b.lua", "sounds/a_1.wav", "LICENSE"] {
            assert!(safe_path(good), "{good}");
        }
        for bad in [
            "../a.shader",
            "/a.shader",
            "a//b.lua",
            "C:/a.lua",
            "a\\b.lua",
            "a.exe",
            "a.shader.exe",
            ".shader",
            "en/",
            "",
            "a/b/c/d.lua",
            "a.dll",
            "x/LICENSE.bat",
            "a.lua:b.lua",
        ] {
            assert!(!safe_path(bad), "{bad}");
        }
    }

    #[test]
    fn rejects_ids_that_escape_the_folder() {
        for id in ["..", "a/b", "a\\b", "", "C:", "Foo"] {
            assert!(!safe_id(id), "{id}");
        }
        assert!(safe_id("3d-effect-2"));
    }
}
