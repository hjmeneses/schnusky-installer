# Schnusky Installer

*[English below](#english)*

Un `.exe` de 5 MB para instalar, actualizar y quitar los plugins Schnusky de OBS desde una sola ventana. Hecho en Rust, primero para Windows.

![La ventana, con dos plugins por actualizar](docs/ventana.png)

- Encuentra OBS solo, y marca lo que tiene actualización.
- Comprueba la suma SHA-256 de cada descarga antes de tocar nada.
- Si OBS está abierto, espera a que lo cierres y sigue solo.
- Antes de cambiar o quitar un plugin guarda una copia. Tu configuración no se borra.
- No pide administrador, salvo que uno haya creado esas carpetas.

**Todavía no hay nada que descargar.** Los shaders llegan después; el plan está en [SPEC.md](SPEC.md).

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

`data/index.json` es la lista de versiones. Se genera con `python tools/make-index.py` a partir de `data/items.json`.

## English

A 5 MB `.exe` to install, update and remove the Schnusky plugins for OBS from a single window. Written in Rust, Windows first.

![The window in English](docs/window.png)

- Finds OBS on its own and ticks whatever has an update.
- Checks the SHA-256 of every download before touching anything.
- If OBS is open, it waits for you to close it and then carries on.
- Keeps a copy before replacing or removing a plugin. Your settings are not deleted.
- Does not ask for administrator rights, unless an administrator created those folders.

**There is nothing to download yet.** Shaders come later; the plan is in [SPEC.md](SPEC.md) (Spanish).

To build it you need [Rust](https://rustup.rs) and the Visual Studio C++ tools: `cargo build --release`. The commands above work from a console too; add `--lang en` for English.

## Licencia / License

MIT
