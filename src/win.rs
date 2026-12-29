//! Lo poco que se le pide directo a Windows.

use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_SUCCESS, GetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, OPEN_EXISTING, VerQueryValueW,
};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MessageBoxW, SW_HIDE, SW_SHOWNORMAL,
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn from_wide(w: &[u16]) -> OsString {
    let end = w.iter().position(|c| *c == 0).unwrap_or(w.len());
    OsString::from_wide(&w[..end])
}

/// Un texto de HKEY_LOCAL_MACHINE; `name` vacío es el valor predeterminado.
pub fn registry_text(key: &str, name: &str) -> Option<OsString> {
    let (key, name) = (wide(key), wide(name));
    let mut buf = [0u16; 1024];
    let mut bytes = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (r == ERROR_SUCCESS).then(|| from_wide(&buf))
}

/// Lo que guarda este programa: respaldos, ajustes y la última lista.
pub fn local_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("Schnusky Installer")
}

/// Versión de un `.exe`: mayor, menor y revisión. Se lee el texto "ProductVersion", porque OBS deja en
/// cero los campos numéricos.
pub fn file_version(path: &Path) -> Option<[u32; 3]> {
    let path = wide(path);
    let mut data;
    unsafe {
        let len = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if len == 0 {
            return None;
        }
        // u64 para que quede alineado
        data = vec![0u64; (len as usize).div_ceil(8)];
        if GetFileVersionInfoW(path.as_ptr(), 0, len, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
    }
    let lang = version_value(&data, "\\VarFileInfo\\Translation")?;
    let [lang, codepage, ..] = lang else {
        return None;
    };
    let key = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\ProductVersion");
    let text = from_wide(version_value(&data, &key)?);
    let v = crate::index::version(text.to_str()?);
    let part = |i: usize| v.get(i).copied().unwrap_or(0);
    (part(0) > 0).then(|| [part(0), part(1), part(2)])
}

/// Un valor del bloque de versión, como palabras de 16 bits.
fn version_value<'a>(data: &'a [u64], key: &str) -> Option<&'a [u16]> {
    let key = wide(key);
    let mut value: *mut c_void = null_mut();
    let mut len = 0u32;
    let all = size_of_val(data);
    unsafe {
        if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut value, &mut len) == 0 {
            return None;
        }
        // Los textos dan su largo en letras y Translation en bytes: se toma lo que quepa en el bloque
        let start = value as usize - data.as_ptr() as usize;
        let words = (len as usize).min((all - start) / 2);
        Some(std::slice::from_raw_parts(value.cast::<u16>(), words))
    }
}

/// Los procesos con ese nombre. La ruta es `None` si Windows no deja verla (otro usuario, administrador).
pub fn processes(exe: &str) -> Vec<Option<PathBuf>> {
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case(exe) {
                found.push(process_path(entry.th32ProcessID));
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| from_wide(&buf[..len as usize]).into())
    }
}

/// Abre una carpeta o una página con el programa de siempre.
pub fn open(target: impl AsRef<OsStr>) {
    shell(None, target.as_ref(), "");
}

fn shell(verb: Option<&str>, file: &OsStr, args: &str) -> bool {
    let (verb, file, args) = (verb.map(wide), wide(file), wide(args));
    let verb = verb.as_ref().map_or(null(), |v| v.as_ptr());
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            verb,
            file.as_ptr(),
            args.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    r as isize > 32
}

/// La ventana de este programa, si es la que se está usando. Solo sirve desde el hilo de la ventana.
pub fn active_window() -> isize {
    unsafe { GetActiveWindow() as isize }
}

/// Corre este programa con permiso de administrador y espera a que termine. `None` si la persona no quiso
/// darlo. `parent` es la ventana sobre la que sale el aviso de Windows.
pub fn run_as_admin(args: &[String], parent: isize) -> Option<u32> {
    let exe = wide(std::env::current_exe().ok()?);
    let args: Vec<String> = args.iter().map(|a| quote(a)).collect();
    let args = wide(args.join(" "));
    let verb = wide(admin_verb());
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.hwnd = parent as _;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_HIDE;
        let started = ShellExecuteExW(&mut info) != 0 && !info.hProcess.is_null();
        let mut code = u32::MAX;
        if started {
            WaitForSingleObject(info.hProcess, INFINITE);
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
        }
        if com >= 0 {
            CoUninitialize();
        }
        started.then_some(code)
    }
}

fn admin_verb() -> &'static str {
    // Para probar todo menos el aviso de Windows, que solo puede aceptar una persona
    if cfg!(debug_assertions) && std::env::var_os("SCHNUSKY_NO_UAC").is_some() {
        return "open";
    }
    "runas"
}

/// `false` solo si faltan permisos para mover o borrar eso; que no exista o esté en uso no cuenta.
pub fn deletable(path: &Path) -> bool {
    let path = wide(path);
    unsafe {
        let handle = CreateFileW(
            path.as_ptr(),
            DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return GetLastError() != ERROR_ACCESS_DENIED;
        }
        CloseHandle(handle);
        true
    }
}

pub fn message(text: &str) {
    let (text, title) = (wide(text), wide("Schnusky Installer"));
    unsafe {
        MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR);
    }
}

/// Que las DLL salgan solo de System32, no de la carpeta de descargas donde suele estar el `.exe`.
pub fn only_system_dlls() {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

/// Comillas como las entiende Windows: las barras solo se duplican antes de una comilla.
fn quote(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// Para que `--list` y compañía escriban en la consola desde donde se llamaron.
pub fn attach_console() {
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_paths_that_end_in_a_slash() {
        assert_eq!(quote("F:\\obs test\\"), "\"F:\\obs test\\\\\"");
        assert_eq!(quote("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote("plain"), "\"plain\"");
    }
}
