# Schnusky Installer

*[English below](#english)*

Un `.exe` de 7 MB para instalar, actualizar y quitar los plugins y shaders Schnusky de OBS desde una sola ventana. Hecho en Rust, primero para Windows.

![La ventana, con dos plugins por actualizar](docs/ventana.png)

- Encuentra OBS solo, y marca lo que tiene actualización.
- Comprueba la suma SHA-256 de cada descarga antes de tocar nada.
- Si OBS está abierto, espera a que lo cierres y sigue solo.
- Antes de cambiar o quitar un plugin guarda una copia. Tu configuración no se borra.
- Encuentra las copias viejas que quedaron en la carpeta de OBS y las cambia por la nueva.
- Pide permiso de administrador solo cuando una carpeta lo exige.
- Los shaders van a `C:\Users\<tú>\Schnusky Shaders`, o a la carpeta que elijas. Se actualizan en su lugar, así que tus filtros de OBS siguen funcionando, y si editaste alguno, tu versión se conserva. Necesitan [obs-shaderfilter](https://github.com/exeldro/obs-shaderfilter), de Exeldro.

### Descargar

**[schnusky-installer.exe](https://github.com/hjmeneses/schnusky-installer/releases/latest/download/schnusky-installer.exe)** · [notas de la versión](https://github.com/hjmeneses/schnusky-installer/releases/latest)

Necesitas Windows 10 u 11 de 64 bits y OBS 33.0.2 o más nuevo. No se instala: ábrelo y listo.

También está en winget. Después de instalarlo, abre otra terminal y escribe `schnusky-installer`:

```
winget install hjmeneses.SchnuskyInstaller
```

Si bajas el `.exe`, Windows mostrará «Windows protegió su PC», porque el programa todavía no tiene firma digital. Para abrirlo: **Más información → Ejecutar de todas formas**. Si quieres comprobar que lo compiló este repo, con GitHub CLI:

```
gh attestation verify schnusky-installer.exe -R hjmeneses/schnusky-installer
```

El diseño y lo que sigue están en [SPEC.md](SPEC.md).

### Compilar

Con [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio:

```
cargo build --release
```

También funciona desde la consola:

```
schnusky-installer --list
schnusky-installer --install live-glass,squircle
schnusky-installer --remove squircle
schnusky-installer --obs D:\OBS-portátil --install all
```

La lista de versiones la arma una Action cada 6 horas, con `tools/make-index.py` y `data/items.json`, y la publica en la rama `data`. La copia de `data/index.json` es la que lleva el programa por si no hay red.

## English

A 7 MB `.exe` to install, update and remove the Schnusky plugins and shaders for OBS from a single window. Written in Rust, Windows first.

![The window in English](docs/window.png)

- Finds OBS on its own and ticks whatever has an update.
- Checks the SHA-256 of every download before touching anything.
- If OBS is open, it waits for you to close it and then carries on.
- Keeps a copy before replacing or removing a plugin. Your settings are not deleted.
- Finds old copies left in the OBS folder and replaces them with the new one.
- Asks for administrator permission only when a folder requires it.
- Shaders go to `C:\Users\<you>\Schnusky Shaders`, or any folder you choose. They are updated in place, so your OBS filters keep working, and if you edited one, your version is kept. They need [obs-shaderfilter](https://github.com/exeldro/obs-shaderfilter), by Exeldro.

### Download

**[schnusky-installer.exe](https://github.com/hjmeneses/schnusky-installer/releases/latest/download/schnusky-installer.exe)** · [release notes](https://github.com/hjmeneses/schnusky-installer/releases/latest)

You need 64-bit Windows 10 or 11 and OBS 33.0.2 or newer. There is nothing to install: just open it.

It is also on winget. After installing it, open a new terminal and type `schnusky-installer`:

```
winget install hjmeneses.SchnuskyInstaller
```

If you download the `.exe`, Windows will show "Windows protected your PC" because the program is not digitally signed yet. To open it: **More info → Run anyway**. The `gh attestation verify` command above shows that this repo built it.

The design and what comes next are in [SPEC.md](SPEC.md) (Spanish).

### Build

To build it you need [Rust](https://rustup.rs) and the Visual Studio C++ tools: `cargo build --release`. The commands above work from a console too; add `--lang en` for English.

## Licencia / License

MIT
