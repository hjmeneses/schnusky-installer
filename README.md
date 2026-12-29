# Schnusky Installer

*[English below](#english)*

Un `.exe` de 5 MB para instalar, actualizar y quitar los plugins y shaders Schnusky de OBS desde una sola ventana. Hecho en Rust, primero para Windows.

![La ventana, con dos plugins por actualizar](docs/ventana.png)

- Encuentra OBS solo, y marca lo que tiene actualización.
- Comprueba la suma SHA-256 de cada descarga antes de tocar nada.
- Si OBS está abierto, espera a que lo cierres y sigue solo.
- Antes de cambiar o quitar un plugin guarda una copia. Tu configuración no se borra.
- No pide administrador, salvo que uno haya creado esas carpetas.
- Los shaders van a `C:\Users\<tú>\Schnusky Shaders`, o a la carpeta que elijas. Se actualizan en su lugar, así que tus filtros de OBS siguen funcionando, y si editaste alguno, tu versión se conserva. Necesitan [obs-shaderfilter](https://github.com/exeldro/obs-shaderfilter), de Exeldro.

**Todavía no hay nada que descargar.** El plan está en [SPEC.md](SPEC.md).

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

A 5 MB `.exe` to install, update and remove the Schnusky plugins and shaders for OBS from a single window. Written in Rust, Windows first.

![The window in English](docs/window.png)

- Finds OBS on its own and ticks whatever has an update.
- Checks the SHA-256 of every download before touching anything.
- If OBS is open, it waits for you to close it and then carries on.
- Keeps a copy before replacing or removing a plugin. Your settings are not deleted.
- Does not ask for administrator rights, unless an administrator created those folders.
- Shaders go to `C:\Users\<you>\Schnusky Shaders`, or any folder you choose. They are updated in place, so your OBS filters keep working, and if you edited one, your version is kept. They need [obs-shaderfilter](https://github.com/exeldro/obs-shaderfilter), by Exeldro.

**There is nothing to download yet.** The plan is in [SPEC.md](SPEC.md) (Spanish).

To build it you need [Rust](https://rustup.rs) and the Visual Studio C++ tools: `cargo build --release`. The commands above work from a console too; add `--lang en` for English.

## Licencia / License

MIT
