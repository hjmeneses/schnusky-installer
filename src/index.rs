//! La lista de lo que se puede instalar (`data/index.json`).

use serde::Deserialize;

use crate::i18n::Lang;

const EMBEDDED: &str = include_str!("../data/index.json");
const URL: &str =
    "https://raw.githubusercontent.com/hjmeneses/schnusky-installer/main/data/index.json";
const OWNER: &str = "https://github.com/hjmeneses/";

#[derive(Deserialize, Clone)]
pub struct Index {
    pub schema: u32,
    pub generated: String,
    pub items: Vec<Item>,
}

#[derive(Deserialize, Clone)]
pub struct Item {
    /// Nombre del módulo: su carpeta, su DLL y cómo se le llama desde la consola.
    pub id: String,
    pub kind: String,
    pub group: String,
    pub name: Text,
    pub about: Text,
    pub version: String,
    pub page: String,
    #[serde(rename = "minObs")]
    pub min_obs: String,
    pub zip: Zip,
}

#[derive(Deserialize, Clone)]
pub struct Text {
    es: String,
    en: String,
}

#[derive(Deserialize, Clone)]
pub struct Zip {
    pub url: String,
    pub size: u64,
    pub sha256: String,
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

pub fn parse(text: &str) -> Result<Index, String> {
    let mut index: Index = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if index.schema != 1 {
        return Err(format!("schema {}", index.schema));
    }
    index.items.retain(|i| i.kind == "plugin"); // los shaders llegan en el hito 2
    for i in &index.items {
        if !safe_id(&i.id) || !i.zip.url.starts_with(OWNER) || i.zip.sha256.len() != 64 {
            return Err(format!("item {:?}", i.id));
        }
    }
    Ok(index)
}

pub fn embedded() -> Index {
    parse(EMBEDDED).expect("data/index.json")
}

/// La lista publicada, si es más nueva que la que trae el programa.
pub fn fetch() -> Option<Index> {
    let bytes = crate::net::get(URL, 1 << 20, |_| {}).ok()?;
    let index = parse(std::str::from_utf8(&bytes).ok()?).ok()?;
    (index.generated > embedded().generated).then_some(index)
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
        assert_eq!(embedded().items.len(), 21);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("v2.1") == version("2.1.0"));
        assert!(version("0.6.0") > version("0.5.0"));
    }

    #[test]
    fn rejects_ids_that_escape_the_folder() {
        for id in ["..", "a/b", "a\\b", "", "C:", "Foo"] {
            assert!(!safe_id(id), "{id}");
        }
        assert!(safe_id("3d-effect-2"));
    }
}
