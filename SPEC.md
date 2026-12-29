# Schnusky Installer: especificación

Un `.exe` chico que instala, actualiza y quita **nuestros** plugins y shaders de OBS desde una sola ventana.

Estado: 2026-12-29. 0.1.0 publicada (hitos 1, 2 y 3); 0.1.1 arregla un cierre al abrir.

## 1. Para qué

- Hoy, quien empieza de cero baja 21 plugins de 21 páginas y descomprime cada uno en su carpeta.
- Los shaders no tienen instalador: hay que bajar el repo y cargar cada archivo a mano.
- [Schnusky Plugin Manager](https://github.com/hjmeneses/schnusky-plugin-manager) vive dentro de OBS, así que no sirve para la primera instalación.

**Qué hace cada uno:** este instalador se ocupa solo de lo nuestro. El Plugin Manager sigue con los plugins de otros autores y la salud de OBS. Si alguien usa los dos, no se estorban: la versión instalada se lee siempre del `manifest.json` del plugin, no de un registro propio.

## 2. Qué no hace

- No instala plugins de otros autores. Si falta alguno, lo dice y abre su página.
- No cierra OBS: espera a que lo cierres.
- No corre en segundo plano, no arranca con Windows y no manda datos de uso.
- No instala OBS.

## 3. La ventana

```
┌ Schnusky Installer ───────────────────────────────────────┐
│ OBS 33.1.0  ·  C:\Program Files\obs-studio                 │
│ [Todo] [Efectos] [Fuentes] [Voz] [Herramientas] [Shaders]  │
│                                                            │
│ [x] Schnusky FX Engine    0.5.0 → 0.6.0    Actualizar      │
│ [ ] Live Glass            0.4.0            Al día          │
│ [x] Shader Dock           —  0.6.0         Instalar        │
│ [ ] Retro TV (shaders)    —  1.2           Instalar        │
│                                                            │
│ 2 elegidos · 2.1 MB                 [Quitar]  [Aplicar]    │
└────────────────────────────────────────────────────────────┘
```

- Al abrir, lo que tiene actualización sale marcado. Lo que no tienes sale sin marcar.
- **Marcar todo** para quien quiera el paquete completo (33 MB los 21 plugins).
- Cada renglón muestra su descripción. La versión es un enlace a su página, con las notas y las capturas.
- Español e inglés, según el idioma de Windows, con un botón para cambiarlo.
- Si hay una versión nueva del instalador, lo avisa arriba con un enlace.

## 4. De dónde salen los datos

Un solo archivo, `index.json`, que una Action de este repo arma cada 6 horas y publica en la rama `data`. El instalador baja ese archivo y nada más hasta que eliges algo.

La Action junta dos cosas:

1. `data/items.json`, escrito a mano: nombre, descripción en español e inglés, grupo, repo, módulo y qué necesita cada uno.
2. La API de GitHub: última versión, dirección del zip, tamaño y su SHA-256 (GitHub ya lo da en el campo `digest`).

```json
{
  "schema": 1,
  "generated": "2026-12-29T18:00:00Z",
  "items": [
    {
      "id": "shader-dock",
      "kind": "plugin",
      "group": "tools",
      "name": { "es": "Shader Dock", "en": "Shader Dock" },
      "about": { "es": "Panel para manejar tus efectos", "en": "Dock to control your effects" },
      "repo": "hjmeneses/shader-dock",
      "version": "0.6.0",
      "minObs": "33.0.2",
      "zip": { "url": "…/shader-dock-0.6.0-windows-x64.zip", "size": 1761953, "sha256": "7e92…" }
    },
    {
      "id": "retro-tv",
      "kind": "shaders",
      "group": "shaders",
      "name": { "es": "Retro TV", "en": "Retro TV" },
      "repo": "hjmeneses/schnusky-retro-tv",
      "version": "1.2",
      "files": [ { "path": "tunel.shader", "url": "…/<commit>/tunel.shader", "size": 7533, "sha256": "…" } ]
    }
  ]
}
```

**Por qué no usar directo el [catálogo de plugins](https://github.com/hjmeneses/schnusky-plugin-catalog):** no trae las sumas ni los shaders, y le faltan dos de nuestros plugins (Animated Image y nuestra versión de Soundboard). De ahí solo se toma la versión mínima de OBS.

Si no hay red se usa el último `index.json` guardado, o el que trae el programa: se ve qué tienes instalado, pero no se puede instalar.

Si el release de un repo está incompleto, la Action conserva la versión anterior de ese renglón y sigue con los demás. Las sumas de los shaders se calculan sobre el commit de la versión, no sobre el tag, porque un tag se puede mover.

## 5. Plugins

Revisado el 2026-12-29: los 21 zip de Windows traen una sola carpeta, `<módulo>/<módulo>.dll` con su `data/manifest.json`, y la versión del manifest coincide con la del release. Es una regla: si un zip no cumple, no se instala.

| Paso | Cómo |
|---|---|
| Encontrar OBS | Registro `HKLM\SOFTWARE\OBS Studio`; la versión, de `obs64.exe` |
| Dónde instalar | `C:\ProgramData\obs-studio\plugins\<módulo>` |
| Versión instalada | `data\manifest.json` de esa carpeta |
| OBS abierto | «Cierra OBS y sigo solo»; se revisa cada segundo |
| Descargar | A una carpeta temporal; se comprueban tamaño y SHA-256 |
| Descomprimir | Se rechazan rutas absolutas, con `..` o fuera de `<módulo>/` |
| Cambiar | Se aparta la carpeta anterior, se pone la nueva y, si algo falla, se regresa la anterior |
| Quitar | La carpeta se mueve al respaldo; no se borra. La configuración del plugin se queda |

- **Respaldos:** `%LOCALAPPDATA%\Schnusky Installer\backups\<módulo>\<versión>`, los 2 últimos de cada uno.
- **Permiso de administrador:** normalmente no hace falta, porque Windows deja crear carpetas ahí. Solo se pide si la carpeta del plugin la puso un administrador, o si hay una copia vieja en Archivos de programa. Se pide una vez para todos, después de bajar y comprobar todo.
- **OBS viejo:** si es menor que `minObs`, el renglón dice qué versión pide y no deja instalar. Hoy casi todos piden OBS 33.0.2 o más nuevo.
- **Copia vieja en Archivos de programa:** si existe `obs-plugins\64bit\<módulo>.dll`, OBS podría cargar esa. Se avisa, y al actualizar se respalda, se quita y queda solo la nueva.

## 6. Shaders

Cinco packs: Loving Spies, Retro TV, Modern TV, Liquid Glass y KR36.

- Van a `C:\Users\<usuario>\Schnusky Shaders\<pack>\`; la carpeta se puede cambiar. No a Documentos: con OneDrive un archivo puede quedar solo en la nube, y OBS no lo encontraría sin internet.
- La ruta **no lleva la versión**. OBS guarda la ruta completa de cada shader, así que al actualizar en el mismo lugar los filtros siguen funcionando.
- Se copian los `.shader`, los `.lua` y los sonidos, con su carpeta `en/`. No se copian pruebas ni herramientas.
- Se cambian archivo por archivo, aunque OBS esté abierto. Un `schnusky-pack.json` en la carpeta guarda la versión y la suma de lo que se puso.
- Si modificaste un archivo, no se pisa: el tuyo se guarda al lado como `nombre.mio.shader` y se avisa. Lo que hayas agregado no se toca, ni al actualizar ni al quitar.
- Botones **Abrir carpeta** y **Copiar ruta**, para cargarlo en OBS.
- Necesitan [obs-shaderfilter](https://github.com/exeldro/obs-shaderfilter), de Exeldro. Si no está, se avisa con un enlace.

## 7. Con qué se hace

- **Rust**, con `eframe`/`egui` para la ventana. Un solo `.exe`, sin instalador ni programas extra.
- `ureq` (descargas), `zip`, `sha2`, `serde_json` y `windows` (registro, procesos y permisos).
- Referencia: [craft-launcher](https://github.com/storytold/craft-launcher), de ArtCraft, que hace algo parecido con las mismas piezas. Si copiamos código suyo, se conserva su licencia.
- La misma lógica sirve sin ventana, para probarla en el CI: `schnusky-installer --list`, `--install shader-dock`, `--remove shader-dock`.
- Licencia MIT.

## 8. Seguridad

- Solo HTTPS, y solo a GitHub.
- Nada se instala sin que coincida su SHA-256.
- Nunca ejecuta lo que descarga.
- Con permiso de administrador corre solo un paso, sin ventana: sacar las carpetas de **nuestros** plugins que el usuario no puede mover. No baja ni instala nada. Lo nuevo se pone después con permisos normales, así que ese plugin ya no lo vuelve a pedir.
- El `.exe` carga las DLL de Windows solo de `System32`, porque suele correr desde Descargas.
- GitHub compila el `.exe` publicado y firma de dónde salió (`gh attestation verify`).
- Sin firma digital, Windows mostrará el aviso de SmartScreen. Se publica la suma del `.exe`, y para el hito 3 se revisa winget y la firma gratuita para código abierto (SignPath Foundation).

**Límite conocido:** la suma viene del mismo GitHub que el zip. Protege contra descargas dañadas, no contra una cuenta robada.

## 9. Hitos

1. **Tobogán.** Ventana con los 21 plugins: ver, instalar, actualizar y quitar. `index.json` armado a mano con un script. Se prueba en el OBS portátil.
2. **Shaders.** Los cinco packs, y la Action que arma `index.json`.
3. **Publicar 0.1.0.** Permiso de administrador bien hecho, capturas, los dos idiomas revisados, CI, winget y README.
4. **Después, si hace falta.** OBS portátil, exportar e importar tu lista, Linux y macOS.

## 10. Decisiones tomadas

Las tomé yo para no frenar; cualquiera se puede cambiar.

| Tema | Decisión | Por qué |
|---|---|---|
| Nombre | Schnusky Installer | Dice lo que hace |
| Lenguaje | Rust | Ventana propia en un solo archivo |
| Sistema | Solo Windows al principio | Es donde usamos y probamos los plugins |
| Shaders | En la carpeta del usuario | Se encuentran fácil y OneDrive no los toca |
| Quitar | Mover a respaldo, no borrar | Permite arrepentirse |
| Actualizarse a sí mismo | Solo avisa | Menos riesgo; winget lo haría solo |
