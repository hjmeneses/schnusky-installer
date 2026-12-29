//! Dónde está OBS, qué versión es, si está abierto y qué hay instalado.

use std::fs;
use std::path::{Path, PathBuf};

use crate::index::version;
use crate::win;

#[derive(Clone)]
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
    /// Solo hay una copia en la carpeta de OBS, donde se instalaban antes.
    Legacy,
    /// Está en los dos lugares, y OBS puede cargar la vieja.
    Double(String),
}

impl State {
    pub fn compare(have: String, latest: &str) -> State {
        match version(&have).cmp(&version(latest)) {
            std::cmp::Ordering::Less => State::Outdated(have),
            std::cmp::Ordering::Equal => State::Current(have),
            std::cmp::Ordering::Greater => State::Newer(have),
        }
    }

    pub fn installed(&self) -> bool {
        *self != State::Missing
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
    pub fn supports(&self, min_obs: &str) -> bool {
        let Some(have) = self.version else {
            return true;
        };
        let need = version(min_obs);
        let part = |i: usize| need.get(i).copied().unwrap_or(0);
        (have[0], have[1]) >= (part(0), part(1))
    }

    fn folder_has(&self, module: &str) -> bool {
        let dll = format!("{module}.dll");
        let folder = self.plugins.join(module);
        folder.join(&dll).is_file() || folder.join("bin\\64bit").join(&dll).is_file()
    }

    /// La DLL de una copia en la carpeta de OBS, donde se instalaban antes.
    pub fn legacy(&self, module: &str) -> Option<PathBuf> {
        let folder = self.dir.as_ref()?.join("obs-plugins\\64bit");
        Some(folder.join(format!("{module}.dll"))).filter(|dll| dll.is_file())
    }

    /// Si para cambiar o quitar ese plugin hace falta un administrador.
    pub fn needs_admin(&self, module: &str) -> bool {
        let folder = self.plugins.join(module);
        !win::deletable(&folder) || self.legacy(module).is_some_and(|dll| !win::deletable(&dll))
    }

    pub fn has(&self, module: &str) -> bool {
        self.folder_has(module) || self.legacy(module).is_some()
    }

    pub fn state(&self, id: &str, latest: &str) -> State {
        let have = installed_version(&self.plugins.join(id));
        match (self.folder_has(id), self.legacy(id).is_some()) {
            (false, false) => State::Missing,
            (false, true) => State::Legacy,
            (true, true) => State::Double(have.unwrap_or_else(|| "?".into())),
            (true, false) => have.map_or(State::Unknown, |have| State::compare(have, latest)),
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

    #[test]
    fn tells_where_each_copy_is() {
        let dir = std::env::temp_dir().join(format!("schnusky-obs-{}", std::process::id()));
        let obs = Obs {
            dir: Some(dir.clone()),
            version: None,
            plugins: dir.join("plugins"),
            portable: true,
        };
        let put = |path: &str, text: &str| {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let state = || obs.state("demo", "1.1");
        assert_eq!(state(), State::Missing);
        put("obs-plugins/64bit/demo.dll", "");
        assert_eq!(state(), State::Legacy);
        put("plugins/demo/demo.dll", "");
        assert_eq!(state(), State::Double("?".into()));
        fs::remove_file(obs.legacy("demo").unwrap()).unwrap();
        assert_eq!(state(), State::Unknown);
        put("plugins/demo/data/manifest.json", r#"{"version": "1.0"}"#);
        assert_eq!(state(), State::Outdated("1.0".into()));
        assert!(!obs.needs_admin("demo"));
        fs::remove_dir_all(dir).unwrap();
    }
}
