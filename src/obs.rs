//! Dónde está OBS, qué versión es, si está abierto y qué hay instalado.

use std::fs;
use std::path::{Path, PathBuf};

use crate::index::{Item, version};
use crate::win;

pub struct Obs {
    /// Carpeta de OBS; `None` si no está instalado.
    pub dir: Option<PathBuf>,
    pub version: Option<[u32; 3]>,
    pub plugins: PathBuf,
    portable: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum State {
    Missing,
    /// Está la carpeta, pero no dice qué versión es.
    Unknown,
    Outdated(String),
    Current(String),
    /// Más nueva que la publicada: una versión de prueba.
    Newer(String),
    /// Hay una copia en Archivos de programa: OBS cargaría dos.
    Legacy,
}

impl State {
    pub fn installed(&self) -> bool {
        !matches!(self, State::Missing | State::Legacy)
    }
}

const EXE: &str = "bin\\64bit\\obs64.exe";

impl Obs {
    /// OBS instalado en Windows, o el portátil que está en `custom`.
    pub fn find(custom: Option<&Path>) -> Result<Obs, String> {
        if let Some(dir) = custom {
            let exe = dir.join(EXE);
            if !exe.is_file() {
                return Err(exe.display().to_string());
            }
            return Ok(Obs {
                version: win::file_version(&exe),
                plugins: dir.join("plugins"),
                dir: Some(dir.to_path_buf()),
                portable: true,
            });
        }
        let dir = ["SOFTWARE\\OBS Studio", "SOFTWARE\\WOW6432Node\\OBS Studio"]
            .iter()
            .filter_map(|k| win::registry_text(k, "").map(PathBuf::from))
            .find(|d| d.join(EXE).is_file());
        let data = std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
        Ok(Obs {
            version: dir.as_ref().and_then(|d| win::file_version(&d.join(EXE))),
            plugins: Path::new(&data).join("obs-studio\\plugins"),
            dir,
            portable: false,
        })
    }

    /// Los plugins de ProgramData los usa cualquier OBS; los de un portátil, solo él.
    pub fn running(&self) -> bool {
        win::processes("obs64.exe").iter().any(|path| {
            match (path, &self.dir) {
                (Some(path), Some(dir)) if self.portable => inside(path, dir),
                _ => true, // si no se puede saber cuál es, se espera
            }
        })
    }

    /// OBS acepta plugins compilados para su misma versión mayor y menor, o para una anterior.
    pub fn supports(&self, item: &Item) -> bool {
        let Some(have) = self.version else {
            return true;
        };
        let need = version(&item.min_obs);
        let part = |i: usize| need.get(i).copied().unwrap_or(0);
        (have[0], have[1]) >= (part(0), part(1))
    }

    pub fn state(&self, item: &Item) -> State {
        let folder = self.plugins.join(&item.id);
        if !folder.join(format!("{}.dll", item.id)).is_file() {
            let old = self.dir.as_ref().is_some_and(|d| {
                d.join("obs-plugins\\64bit")
                    .join(format!("{}.dll", item.id))
                    .is_file()
            });
            return if old { State::Legacy } else { State::Missing };
        }
        let Some(have) = installed_version(&folder) else {
            return State::Unknown;
        };
        match version(&have).cmp(&version(&item.version)) {
            std::cmp::Ordering::Less => State::Outdated(have),
            std::cmp::Ordering::Equal => State::Current(have),
            std::cmp::Ordering::Greater => State::Newer(have),
        }
    }
}

pub fn installed_version(folder: &Path) -> Option<String> {
    let text = fs::read_to_string(folder.join("data\\manifest.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let v = json.get("version")?.as_str()?.trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn inside(path: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let dir = norm(dir);
    norm(path).starts_with(&format!("{}\\", dir.trim_end_matches('\\')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_ignores_case_and_similar_names() {
        let p = Path::new("F:\\OBS\\bin\\64bit\\obs64.exe");
        assert!(inside(p, Path::new("f:/obs/")));
        assert!(!inside(p, Path::new("F:\\OB")));
    }
}
