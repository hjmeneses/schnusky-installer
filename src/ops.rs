//! Instalar y quitar. Nada se toca hasta tener el zip comprobado y descomprimido; la carpeta anterior se
//! respalda antes del cambio y, si algo falla a medias, vuelve a su lugar.

use std::cell::Cell;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::i18n::Lang;
use crate::index::{Download, Item};
use crate::obs::{Obs, installed_version};
use crate::{net, win};

const MAX_UNPACKED: u64 = 500 << 20;
const KEEP_BACKUPS: usize = 2;

#[derive(Debug)]
pub enum Fail {
    ObsOpen,
    /// Windows no dejó escribir: hace falta un administrador.
    Denied,
    /// Otro programa tiene abierto un archivo.
    Busy,
    /// La carpeta de los shaders no se deja escribir. Ser administrador no lo arregla.
    Folder(PathBuf),
    Net(String),
    Sum,
    Zip(String),
    Disk(String),
}

impl Fail {
    /// Para contarle a la ventana qué pasó en la parte que corre como administrador.
    pub fn code(&self) -> u8 {
        match self {
            Fail::ObsOpen => 10,
            Fail::Denied => 11,
            Fail::Busy => 12,
            _ => 13,
        }
    }

    pub fn from_code(code: u32) -> Fail {
        match code {
            10 => Fail::ObsOpen,
            11 => Fail::Denied,
            12 => Fail::Busy,
            code => Fail::Disk(format!("admin {code}")),
        }
    }

    pub fn text(&self, l: Lang) -> String {
        match self {
            Fail::ObsOpen => l.t("OBS está abierto", "OBS is open").into(),
            Fail::Denied => l
                .t(
                    "Hace falta permiso de administrador",
                    "Administrator permission is needed",
                )
                .into(),
            Fail::Busy => l
                .t(
                    "Otro programa está usando sus archivos",
                    "Another program is using its files",
                )
                .into(),
            Fail::Folder(dir) => format!(
                "{} {}",
                l.t(
                    "Windows no dejó escribir. Elige otra carpeta para los shaders:",
                    "Windows did not allow writing. Choose another folder for the shaders:"
                ),
                dir.display()
            ),
            Fail::Net(e) => format!("{}: {e}", l.t("No se pudo descargar", "Could not download")),
            Fail::Sum => l
                .t(
                    "La descarga llegó dañada y no se instaló. Vuelve a intentarlo",
                    "The download was damaged and was not installed. Try again",
                )
                .into(),
            Fail::Zip(e) => format!(
                "{}: {e}",
                l.t(
                    "El zip no tiene la forma esperada",
                    "The zip is not laid out as expected"
                )
            ),
            Fail::Disk(e) => format!("{}: {e}", l.t("Error de disco", "Disk error")),
        }
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        const SHARING_VIOLATION: i32 = 32;
        match e.raw_os_error() {
            Some(SHARING_VIOLATION) => Fail::Busy,
            _ if e.kind() == io::ErrorKind::PermissionDenied => Fail::Denied,
            _ => Fail::Disk(e.to_string()),
        }
    }
}

/// Un plugin ya bajado, comprobado y descomprimido; solo falta ponerlo en su lugar.
pub struct Staged {
    id: String,
    work: Work,
}

/// Baja y comprueba, sin tocar lo instalado. `progress` recibe los bytes descargados.
pub fn stage(
    obs: &Obs,
    item: &Item,
    zip: &Download,
    progress: impl FnMut(u64),
) -> Result<Staged, Fail> {
    if obs.running() {
        return Err(Fail::ObsOpen); // que no baje en vano
    }
    let zip = download(zip, progress)?;
    let work = Work::new(obs, &item.id)?;
    unpack(&zip, item, &work.new)?;
    let id = item.id.clone();
    Ok(Staged { id, work })
}

impl Staged {
    pub fn place(&self, obs: &Obs) -> Result<(), Fail> {
        check(obs, &self.id)?;
        fs::create_dir_all(&obs.plugins)?;
        swap(&obs.plugins.join(&self.id), &self.id, &self.work)?;
        remove_legacy(obs, &self.id)
    }
}

/// Antes de tocar nada: OBS cerrado y permiso para todo.
fn check(obs: &Obs, id: &str) -> Result<(), Fail> {
    if obs.running() {
        return Err(Fail::ObsOpen);
    }
    if obs.needs_admin(id) {
        return Err(Fail::Denied);
    }
    Ok(())
}

/// Los bytes, solo si coinciden con el tamaño y la suma de la lista.
pub fn download(from: &Download, progress: impl FnMut(u64)) -> Result<Vec<u8>, Fail> {
    let data = net::get(&from.url, from.size, progress).map_err(Fail::Net)?;
    if data.len() as u64 != from.size || sha256(&data) != from.sha256 {
        return Err(Fail::Sum);
    }
    Ok(data)
}

/// Guarda el plugin en los respaldos y lo saca de OBS, con todo y su copia vieja.
pub fn remove(obs: &Obs, id: &str) -> Result<(), Fail> {
    check(obs, id)?;
    let target = obs.plugins.join(id);
    if target.exists() {
        let work = Work::new(obs, id)?;
        back_up(&target, id)?;
        set_aside(&target, &work.old)?;
    }
    remove_legacy(obs, id)
}

/// Respalda todo lo que haya de ese plugin. Leer no pide permiso de administrador.
pub fn back_up_all(obs: &Obs, id: &str) -> Result<(), Fail> {
    let target = obs.plugins.join(id);
    if target.exists() {
        back_up(&target, id)?;
    }
    back_up_legacy(obs, id)
}

/// Lo único que se hace con permiso de administrador: sacar un plugin que el usuario no puede mover. Ya
/// está respaldado (`back_up_all`), y lo nuevo se pone después, sin ese permiso.
pub fn clear(obs: &Obs, id: &str) -> Result<(), Fail> {
    check(obs, id)?;
    let target = obs.plugins.join(id);
    if target.exists() {
        let work = Work::new(obs, id)?;
        set_aside(&target, &work.old)?;
    }
    delete_legacy(obs, id)
}

fn remove_legacy(obs: &Obs, id: &str) -> Result<(), Fail> {
    back_up_legacy(obs, id)?;
    delete_legacy(obs, id)
}

/// Los archivos de la copia que está en la carpeta de OBS, y su carpeta de datos.
fn legacy_parts(obs: &Obs, id: &str) -> Option<(Vec<PathBuf>, PathBuf)> {
    let dll = obs.legacy(id)?;
    let data = obs.dir.as_ref()?.join("data\\obs-plugins").join(id);
    let files = [dll.clone(), dll.with_extension("pdb")];
    Some((files.into_iter().filter(|f| f.is_file()).collect(), data))
}

fn back_up_legacy(obs: &Obs, id: &str) -> Result<(), Fail> {
    let Some((files, data)) = legacy_parts(obs, id) else {
        return Ok(());
    };
    save_backup(id, "obs-plugins", |to| {
        fs::create_dir_all(to)?;
        for file in &files {
            fs::copy(file, to.join(file.file_name().unwrap_or_default()))?;
        }
        if data.is_dir() {
            copy_dir(&data, &to.join("data"))?;
        }
        Ok(())
    })?;
    Ok(())
}

fn delete_legacy(obs: &Obs, id: &str) -> Result<(), Fail> {
    let Some((files, data)) = legacy_parts(obs, id) else {
        return Ok(());
    };
    // Primero la DLL: si no se puede, la copia queda entera
    for file in files {
        fs::remove_file(file)?;
    }
    if data.is_dir() {
        fs::remove_dir_all(data)?;
    }
    Ok(())
}

pub fn backups_dir() -> PathBuf {
    win::local_data().join("backups")
}

/// Carpeta de trabajo, junto a la de plugins para que mover sea instantáneo. Se limpia sola.
struct Work {
    root: PathBuf,
    new: PathBuf,
    old: PathBuf,
    keep: Cell<bool>,
}

impl Work {
    fn new(obs: &Obs, id: &str) -> Result<Work, Fail> {
        let base = obs.plugins.parent().unwrap_or(&obs.plugins);
        let root = base.join(format!("schnusky-installer-{}-{id}", std::process::id()));
        fs::create_dir_all(base)?;
        fs::create_dir(&root)?; // si ya existe no es de este programa: no se usa
        Ok(Work {
            new: root.join("new"),
            old: root.join("old"),
            root,
            keep: Cell::new(false),
        })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if !self.keep.get() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// Descomprime `<id>/…` en `into`. Rechaza el zip entero si algo se sale de esa carpeta.
fn unpack(zip: &[u8], item: &Item, into: &Path) -> Result<(), Fail> {
    let bad = |e: &str| Fail::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| bad(&e.to_string()))?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| bad(&e.to_string()))?;
        let name = entry.name().map_err(|e| bad(&e.to_string()))?.into_owned();
        let inner = inner_path(&name, &item.id).ok_or_else(|| bad(&name))?;
        if entry.is_symlink() {
            return Err(bad(&name));
        }
        let out = into.join(&inner);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if inner.as_os_str().is_empty() {
            return Err(bad(&name));
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        // El tamaño declarado puede mentir: el límite se aplica a lo que sale de verdad
        let mut limited = io::Read::take(&mut entry, MAX_UNPACKED - total + 1);
        total += io::copy(&mut limited, &mut fs::File::create(&out)?)?;
        if total > MAX_UNPACKED {
            return Err(bad("size"));
        }
    }
    if !into.join(format!("{}.dll", item.id)).is_file() {
        return Err(bad(&format!("{}.dll", item.id)));
    }
    if installed_version(into).as_deref() != Some(item.version.as_str()) {
        return Err(bad("manifest.json"));
    }
    Ok(())
}

/// `live-glass/data/x` → `data/x`; `None` si no empieza con el id o trae algo raro.
fn inner_path(name: &str, id: &str) -> Option<PathBuf> {
    if name.contains([':', '\\', '\0']) {
        return None;
    }
    let mut parts = Path::new(name).components();
    if parts.next()? != Component::Normal(id.as_ref()) {
        return None;
    }
    let mut out = PathBuf::new();
    for p in parts {
        match p {
            Component::Normal(p) => out.push(p),
            _ => return None,
        }
    }
    Some(out)
}

fn swap(target: &Path, id: &str, work: &Work) -> Result<(), Fail> {
    let had = target.exists();
    if had {
        back_up(target, id)?;
        set_aside(target, &work.old)?;
    }
    let Err(e) = rename(&work.new, target) else {
        return Ok(());
    };
    if had && rename(&work.old, target).is_err() {
        // Ni la nueva ni la anterior: la carpeta de trabajo se queda, con la anterior dentro
        work.keep.set(true);
        return Err(Fail::Disk(format!("{e} ({})", work.old.display())));
    }
    Err(e.into())
}

/// El antivirus suele retener un momento las DLL recién escritas: se insiste un par de segundos.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if tries < 10 && matches!(e.raw_os_error(), Some(5 | 32)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            result => return result,
        }
    }
}

/// Mover una carpeta con un archivo abierto da "acceso denegado", igual que si faltara permiso: se
/// distinguen para no pedir un administrador en vano.
fn set_aside(target: &Path, old: &Path) -> Result<(), Fail> {
    fs::rename(target, old).map_err(|e| match Fail::from(e) {
        Fail::Denied if in_use(target) => Fail::Busy,
        other => other,
    })
}

fn in_use(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            return in_use(&e.path());
        }
        let open = fs::OpenOptions::new().append(true).open(e.path());
        matches!(open.map_err(Fail::from), Err(Fail::Busy))
    })
}

fn back_up(target: &Path, id: &str) -> Result<(), Fail> {
    // Una carpeta enlazada (de quien desarrolla el plugin) no se copia ni se mueve
    if fs::symlink_metadata(target)?.file_type().is_symlink() {
        return Err(Fail::Disk(format!("link: {}", target.display())));
    }
    let version = installed_version(target).unwrap_or_else(|| "unknown".into());
    save_backup(id, &version, |to| copy_dir(target, to))?;
    Ok(())
}

/// Un respaldo en `backups\\<id>\\<version>`; `fill` copia lo que lleve dentro.
pub fn save_backup(
    id: &str,
    version: &str,
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let version: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let all = backups_dir().join(id);
    // Primero a un nombre provisional: un respaldo a medias nunca parece completo
    let partial = all.join("partial");
    let done = all.join(match version.trim_matches('.') {
        "" => "unknown",
        version => version,
    });
    if partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    fill(&partial)?;
    if done.exists() {
        fs::remove_dir_all(&done)?;
    }
    fs::rename(&partial, &done)?;
    prune(&all, &done);
    Ok(())
}

/// Deja los respaldos más nuevos. `latest` es el que se acaba de hacer.
fn prune(all: &Path, latest: &Path) {
    let Ok(entries) = fs::read_dir(all) else {
        return;
    };
    let mut others: Vec<_> = entries
        .flatten()
        .filter(|e| e.path() != latest)
        .filter_map(|e| Some((e.metadata().ok()?.created().ok()?, e.path())))
        .collect();
    others.sort();
    others.reverse();
    for (_, path) in others.into_iter().skip(KEEP_BACKUPS - 1) {
        let _ = fs::remove_dir_all(path);
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let out = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &out)?;
        } else {
            fs::copy(entry.path(), out)?;
        }
    }
    Ok(())
}

pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_inside_the_plugin_folder() {
        assert_eq!(inner_path("a/data/x.ini", "a"), Some("data/x.ini".into()));
        assert_eq!(inner_path("a/", "a"), Some("".into()));
        for bad in [
            "b/x", "a/../b/x", "/a/x", "../a", "a/c:x", "a\\x", "C:/a", "",
        ] {
            assert_eq!(inner_path(bad, "a"), None, "{bad}");
        }
    }

    fn item() -> Item {
        let mut item = crate::index::embedded().items.remove(0);
        item.id = "demo".into();
        item.version = "1.2.0".into();
        item
    }

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write;
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(text.as_bytes()).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    fn try_unpack(name: &str, files: &[(&str, &str)]) -> Result<(), Fail> {
        let dir = std::env::temp_dir().join(format!("schnusky-test-{}-{name}", std::process::id()));
        let result = unpack(&zip_of(files), &item(), &dir.join("new"));
        assert!(!dir.join("outside").exists());
        let _ = fs::remove_dir_all(dir);
        result
    }

    const DLL: (&str, &str) = ("demo/demo.dll", "x");
    const MANIFEST: (&str, &str) = ("demo/data/manifest.json", r#"{"version": "1.2.0"}"#);

    #[test]
    fn unpacks_a_good_zip() {
        assert!(try_unpack("good", &[DLL, MANIFEST]).is_ok());
    }

    #[test]
    fn rejects_zips_that_are_not_the_plugin() {
        let old = ("demo/data/manifest.json", r#"{"version": "1.1.0"}"#);
        for (name, files) in [
            (
                "traversal",
                vec![DLL, MANIFEST, ("demo/../../outside", "x")],
            ),
            ("other", vec![DLL, MANIFEST, ("other/x.dll", "x")]),
            ("absolute", vec![DLL, MANIFEST, ("/outside", "x")]),
            ("no-dll", vec![MANIFEST]),
            ("no-manifest", vec![DLL]),
            ("version", vec![DLL, old]),
        ] {
            let result = try_unpack(name, &files);
            assert!(matches!(result, Err(Fail::Zip(_))), "{name}: {result:?}");
        }
    }

    fn work_in(name: &str) -> Work {
        let root =
            std::env::temp_dir().join(format!("schnusky-work-{}-{name}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        Work {
            new: root.join("new"),
            old: root.join("old"),
            root,
            keep: Cell::new(false),
        }
    }

    #[test]
    fn the_work_folder_stays_only_if_it_holds_the_last_copy() {
        for keep in [false, true] {
            let work = work_in(if keep { "keep" } else { "clean" });
            let root = work.root.clone();
            work.keep.set(keep);
            drop(work);
            assert_eq!(root.exists(), keep);
            let _ = fs::remove_dir(root);
        }
    }

    #[test]
    fn hex_is_lowercase_and_padded() {
        assert_eq!(hex(&[0, 0xab, 0x0f]), "00ab0f");
    }
}
