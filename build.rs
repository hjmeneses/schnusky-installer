//! Icono, versión y manifiesto del `.exe`. El manifiesto pide correr sin administrador: sin él, Windows
//! supone que un "installer" siempre lo necesita.

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon.ico");
    // Las DLL de Windows, solo de System32: el .exe suele correr desde Descargas, donde cualquiera deja una
    println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set_manifest(MANIFEST)
        .set("ProductName", "Schnusky Installer")
        .set("FileDescription", "Schnusky Installer")
        .compile()
}
