//! Los packs de shaders: archivos sueltos en una carpeta de la persona.
//!
//! OBS guarda la ruta completa de cada shader, así que se actualizan en su lugar, uno por uno. Un registro
//! en la carpeta dice qué puso el programa; lo que no coincide con él es de la persona y no se borra.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::index::{Item, PackFile, safe_path};
use crate::obs::State;
use crate::ops::{self, Fail};
use crate::win;

const RECORD: &str = "schnusky-pack.json";
const SETTINGS: &str = "settings.json";
/// El plugin de Exeldro que los dibuja.
pub const ENGINE: &str = "obs-shaderfilter";
pub const ENGINE_PAGE: &str = "https://github.com/exeldro/obs-shaderfilter/releases/latest";

#[derive(Clone)]
pub struct Packs {
    pub dir: PathBuf,
}

#[derive(Serialize, Deserialize, Default)]
struct Record {
    version: String,
    /// Ruta dentro del pack → SHA-256 de lo que se puso.
    files: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    shaders: Option<PathBuf>,
}

impl Packs {
    pub fn find(custom: Option<&Path>) -> Packs {
        let saved = || {
            let text = fs::read_to_string(win::local_data().join(SETTINGS)).ok()?;
            serde_json::from_str::<Settings>(&text).ok()?.shaders
        };
        let dir = custom.map(Path::to_path_buf).or_else(saved);
        Packs {
            dir: dir.unwrap_or_else(default_dir),
        }
    }

    /// Usa `dir` desde ahora y la próxima vez. Lo ya instalado se queda donde está: OBS lo busca ahí.
    pub fn choose(&mut self, dir: PathBuf) {
        let settings = Settings {
            shaders: Some(dir.clone()),
        };
        self.dir = dir;
        let to = win::local_data();
        if let Ok(text) = serde_json::to_string_pretty(&settings) {
            let _ = fs::create_dir_all(&to).and_then(|()| fs::write(to.join(SETTINGS), text));
        }
    }

    pub fn folder(&self, id: &str) -> PathBuf {
        self.dir.join(id)
    }

    pub fn state(&self, id: &str, latest: &str) -> State {
        let folder = self.folder(id);
        let Some(record) = Record::read(&folder) else {
            return State::Missing;
        };
        if record.files.keys().any(|p| !folder.join(p).is_file()) {
            return State::Unknown; // faltan archivos
        }
        State::compare(record.version, latest)
    }

    /// Devuelve los nombres con que se guardaron los archivos que la persona había cambiado.
    pub fn install(
        &self,
        item: &Item,
        files: &[PackFile],
        mine: &str,
        mut progress: impl FnMut(u64),
    ) -> Result<Vec<String>, Fail> {
        let folder = self.folder(&item.id);
        // Primero se baja y comprueba todo; hasta entonces no se toca la carpeta
        let mut fresh = Vec::new();
        let mut done = 0;
        for file in files {
            if hash(&folder.join(&file.path)).as_deref() != Some(&file.download.sha256) {
                let data = ops::download(&file.download, |bytes| progress(done + bytes))?;
                fresh.push((file, data));
            }
            done += file.download.size;
            progress(done);
        }
        self.write(item, files, &fresh, mine)
            .map_err(|e| self.explain(e))
    }

    fn write(
        &self,
        item: &Item,
        files: &[PackFile],
        fresh: &[(&PackFile, Vec<u8>)],
        mine: &str,
    ) -> io::Result<Vec<String>> {
        let folder = self.folder(&item.id);
        let old = Record::read(&folder).unwrap_or_default();
        old.back_up(&folder, &item.id)?;
        let mut kept = Vec::new();
        for (file, data) in fresh {
            let target = folder.join(&file.path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            if target.exists() && hash(&target).as_ref() != old.files.get(&file.path) {
                let free = free_name(&target, mine);
                ops::rename(&target, &free)?;
                kept.push(file_name(&free));
            }
            // Con otro nombre y luego el cambio: OBS nunca lee un shader a medias
            let partial = target.with_extension("partial");
            fs::write(&partial, data)?;
            if let Err(e) = ops::rename(&partial, &target) {
                let _ = fs::remove_file(&partial);
                return Err(e);
            }
        }
        // Lo que ya no trae la versión nueva
        for (path, sum) in &old.files {
            let target = folder.join(path);
            if files.iter().all(|f| f.path != *path) && hash(&target).as_ref() == Some(sum) {
                fs::remove_file(target)?;
            }
        }
        // Al final: si algo falló antes, sigue saliendo como pendiente y se puede repetir
        let record = Record {
            version: item.version.clone(),
            files: files
                .iter()
                .map(|f| (f.path.clone(), f.download.sha256.clone()))
                .collect(),
        };
        fs::write(folder.join(RECORD), serde_json::to_string_pretty(&record)?)?;
        Ok(kept)
    }

    /// Quita lo que puso el programa. Devuelve lo que se quedó porque la persona lo cambió.
    pub fn remove(&self, id: &str) -> Result<Vec<String>, Fail> {
        self.erase(id).map_err(|e| self.explain(e))
    }

    fn erase(&self, id: &str) -> io::Result<Vec<String>> {
        let folder = self.folder(id);
        let Some(record) = Record::read(&folder) else {
            return Ok(Vec::new());
        };
        record.back_up(&folder, id)?;
        let mut kept = Vec::new();
        for (path, sum) in &record.files {
            let target = folder.join(path);
            match hash(&target) {
                Some(have) if have == *sum => fs::remove_file(target)?,
                Some(_) => kept.push(file_name(&target)),
                None => {}
            }
        }
        fs::remove_file(folder.join(RECORD))?;
        // `remove_dir` solo quita carpetas vacías
        for path in record.files.keys() {
            if let Some(parent) = folder.join(path).parent() {
                let _ = fs::remove_dir(parent);
            }
        }
        let _ = fs::remove_dir(&folder);
        Ok(kept)
    }

    fn explain(&self, e: io::Error) -> Fail {
        match Fail::from(e) {
            Fail::Denied => Fail::Folder(self.dir.clone()),
            other => other,
        }
    }
}

/// En la carpeta del usuario y no en Documentos: ahí OneDrive puede dejar un archivo solo en la nube, y OBS
/// no lo encontraría sin internet.
fn default_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map_or_else(win::local_data, PathBuf::from);
    home.join("Schnusky Shaders")
}

impl Record {
    fn read(folder: &Path) -> Option<Record> {
        let text = fs::read_to_string(folder.join(RECORD)).ok()?;
        let mut record: Record = serde_json::from_str(&text).ok()?;
        // Es un archivo editable: que no pueda señalar fuera de su carpeta
        record.files.retain(|path, _| safe_path(path));
        Some(record)
    }

    fn back_up(&self, folder: &Path, id: &str) -> io::Result<()> {
        if self.files.is_empty() {
            return Ok(());
        }
        ops::save_backup(id, &self.version, |to| {
            for path in self.files.keys().filter(|p| folder.join(p).is_file()) {
                let out = to.join(path);
                fs::create_dir_all(out.parent().unwrap_or(to))?;
                fs::copy(folder.join(path), out)?;
            }
            fs::create_dir_all(to)
        })
    }
}

fn hash(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|data| ops::sha256(&data))
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// `tunel.shader` → `tunel.mio.shader`, o `tunel.mio-2.shader` si ese ya existe.
fn free_name(path: &Path, mine: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path
        .extension()
        .map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let name = |n: u32| match n {
        1 => path.with_file_name(format!("{stem}.{mine}{end}")),
        n => path.with_file_name(format!("{stem}.{mine}-{n}{end}")),
    };
    (1..).map(name).find(|p| !p.exists()).expect("endless")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Download;

    /// Una carpeta de shaders de mentira. Al terminar se va, con sus respaldos.
    struct Temp {
        packs: Packs,
        id: String,
    }

    impl Temp {
        fn new(name: &str) -> Temp {
            let id = format!("zz-test-{name}-{}", std::process::id());
            Temp {
                packs: Packs {
                    dir: std::env::temp_dir().join(&id),
                },
                id,
            }
        }

        fn put(&self, version: &str, files: &[(&str, &str)]) -> Vec<String> {
            let mut item = crate::index::embedded().items.remove(0);
            item.id = self.id.clone();
            item.version = version.into();
            let list: Vec<PackFile> = files
                .iter()
                .map(|(path, text)| PackFile {
                    path: path.to_string(),
                    download: Download {
                        url: String::new(),
                        size: text.len() as u64,
                        sha256: ops::sha256(text.as_bytes()),
                    },
                })
                .collect();
            let folder = self.packs.folder(&self.id);
            let fresh: Vec<_> = list
                .iter()
                .zip(files)
                .filter(|(f, _)| hash(&folder.join(&f.path)).as_ref() != Some(&f.download.sha256))
                .map(|(f, (_, text))| (f, text.as_bytes().to_vec()))
                .collect();
            self.packs.write(&item, &list, &fresh, "mio").unwrap()
        }

        fn state(&self, latest: &str) -> State {
            self.packs.state(&self.id, latest)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.packs.dir);
            let _ = fs::remove_dir_all(ops::backups_dir().join(&self.id));
        }
    }

    #[test]
    fn updates_in_place_and_never_loses_what_the_person_changed() {
        let t = Temp::new("update");
        let folder = t.packs.folder(&t.id);
        let read = |p: &str| fs::read_to_string(folder.join(p)).ok();

        assert_eq!(t.state("1.0"), State::Missing);
        let first = [("a.shader", "a1"), ("b.shader", "b1"), ("en/c.lua", "c1")];
        assert!(t.put("1.0", &first).is_empty());
        assert_eq!(t.state("1.0"), State::Current("1.0".into()));
        assert_eq!(t.state("1.1"), State::Outdated("1.0".into()));

        fs::write(folder.join("a.shader"), "changed").unwrap();
        fs::write(folder.join("notes.txt"), "notes").unwrap();
        let kept = t.put("1.1", &[("a.shader", "a2"), ("en/c.lua", "c1")]);
        assert_eq!(kept, ["a.mio.shader"]);
        assert_eq!(read("a.shader").as_deref(), Some("a2"));
        assert_eq!(read("a.mio.shader").as_deref(), Some("changed"));
        assert_eq!(read("b.shader"), None, "gone in 1.1");
        assert_eq!(read("en/c.lua").as_deref(), Some("c1"));

        fs::remove_file(folder.join("en/c.lua")).unwrap();
        assert_eq!(t.state("1.1"), State::Unknown);
        t.put("1.1", &[("a.shader", "a2"), ("en/c.lua", "c1")]);
        assert_eq!(t.state("1.1"), State::Current("1.1".into()));

        fs::write(folder.join("en/c.lua"), "changed too").unwrap();
        assert_eq!(t.packs.erase(&t.id).unwrap(), ["c.lua"]);
        assert_eq!(read("a.shader"), None);
        assert_eq!(read("en/c.lua").as_deref(), Some("changed too"));
        assert_eq!(read("notes.txt").as_deref(), Some("notes"));
        assert_eq!(t.state("1.1"), State::Missing);
    }

    #[test]
    fn removing_an_untouched_pack_leaves_nothing() {
        let t = Temp::new("clean");
        t.put("1.0", &[("a.shader", "a"), ("en/b.shader", "b")]);
        assert!(t.packs.erase(&t.id).unwrap().is_empty());
        assert!(!t.packs.folder(&t.id).exists());
    }

    #[test]
    fn a_record_cannot_point_outside_its_folder() {
        let t = Temp::new("record");
        fs::create_dir_all(&t.packs.dir).unwrap();
        let text = r#"{"version": "1", "files": {"../x.shader": "0", "a.shader": "0"}}"#;
        fs::write(t.packs.dir.join(RECORD), text).unwrap();
        let record = Record::read(&t.packs.dir).unwrap();
        assert_eq!(record.files.keys().collect::<Vec<_>>(), ["a.shader"]);
    }
}
