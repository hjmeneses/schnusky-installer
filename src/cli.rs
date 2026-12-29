//! Lo mismo que la ventana, para la consola y las pruebas.

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::i18n::Lang;
use crate::index::{self, Index, Item};
use crate::job::{self, Act, Step};
use crate::obs::{Obs, State};
use crate::ops::{self, Fail};
use crate::packs::Packs;
use crate::place::{Places, done_text, missing_obs};
use crate::settings::Settings;

pub const HELP: &str = "\
schnusky-installer                       abre la ventana / opens the window
schnusky-installer --list                qué hay y qué tienes / what there is and what you have
schnusky-installer --install a,b | all   instala o actualiza / installs or updates
schnusky-installer --remove a,b          quita, con respaldo / removes, keeping a backup

  --obs CARPETA     un OBS portátil / a portable OBS
  --shaders CARPETA dónde van los shaders / where the shaders go
  --index ARCHIVO   otra lista / another list
  --lang es|en";

#[derive(Default)]
pub struct Args {
    pub list: bool,
    pub install: Vec<String>,
    pub remove: Vec<String>,
    /// Solo lo usa la ventana, para la parte que corre como administrador.
    pub clear: Vec<String>,
    pub obs: Option<PathBuf>,
    pub shaders: Option<PathBuf>,
    pub index: Option<PathBuf>,
    pub lang: Option<Lang>,
    pub help: bool,
}

impl Args {
    pub fn is_console(&self) -> bool {
        self.list
            || self.help
            || [&self.install, &self.remove, &self.clear]
                .iter()
                .any(|ids| !ids.is_empty())
    }

    pub fn lang(&self) -> Lang {
        self.lang
            .or_else(|| Settings::load().lang)
            .unwrap_or_else(Lang::system)
    }

    /// La lista de `--index` o la que trae el programa.
    pub fn load_index(&self) -> Result<Index, String> {
        match &self.index {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                index::parse(&text)
            }
            None => Ok(index::stored()),
        }
    }

    pub fn places(&self) -> Result<Places, String> {
        Ok(Places {
            obs: Obs::find(self.obs.as_deref())?,
            packs: Packs::find(self.shaders.as_deref()),
        })
    }
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg}: ?"));
        let ids = |v: String| -> Vec<String> {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        match arg.as_str() {
            "--list" => out.list = true,
            "--help" | "-h" => out.help = true,
            "--install" => out.install = ids(value()?),
            "--remove" => out.remove = ids(value()?),
            "--clear" => out.clear = ids(value()?),
            "--obs" => out.obs = Some(value()?.into()),
            "--shaders" => out.shaders = Some(value()?.into()),
            "--index" => out.index = Some(value()?.into()),
            "--lang" => {
                out.lang = Some(match value()?.as_str() {
                    "es" => Lang::Es,
                    "en" => Lang::En,
                    other => return Err(format!("--lang {other}: ?")),
                })
            }
            other => return Err(format!("{other}: ?")),
        }
    }
    Ok(out)
}

pub fn run(args: &Args) -> ExitCode {
    if args.help {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let l = args.lang();
    let (index, places) = match (load(args), args.places()) {
        (Ok(index), Ok(places)) => (index, places),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if args.list {
        return list(&index, &places, l);
    }
    if !args.clear.is_empty() {
        return clear(&index, &places, &args.clear);
    }
    let mut failed = false;
    for (ids, install) in [(&args.remove, false), (&args.install, true)] {
        for id in ids {
            let items: Vec<&Item> = index
                .items
                .iter()
                .filter(|i| i.id == *id || (install && id == "all"))
                .collect();
            if items.is_empty() {
                eprintln!("{id}: {}", l.t("no está en la lista", "not in the list"));
                failed = true;
            }
            for item in items {
                match act(&places, item, install, l) {
                    Ok(text) => println!("{}: {text}", item.id),
                    Err(text) => {
                        eprintln!("{}: {text}", item.id);
                        failed = true;
                    }
                }
            }
        }
    }
    ExitCode::from(u8::from(failed))
}

fn load(args: &Args) -> Result<Index, String> {
    let index = args.load_index()?;
    if args.index.is_some() {
        return Ok(index);
    }
    Ok(index::fetch(&index.generated).unwrap_or(index))
}

/// Intenta todos y devuelve el código del primer fallo.
fn clear(index: &Index, places: &Places, ids: &[String]) -> ExitCode {
    let mut code = 0;
    for item in index.items.iter().filter(|i| i.is_plugin()) {
        if ids.contains(&item.id)
            && let Err(e) = ops::clear(&places.obs, &item.id)
            && code == 0
        {
            code = e.code();
        }
    }
    ExitCode::from(code)
}

fn act(places: &Places, item: &Item, install: bool, l: Lang) -> Result<String, String> {
    let state = places.state(item);
    let act = if install { Act::Install } else { Act::Remove };
    if !install && !state.installed() {
        return Err(l.t("no está instalado", "not installed").into());
    }
    if install {
        if let State::Current(_) | State::Newer(_) = state {
            return Ok(l.t("ya está al día", "already up to date").into());
        }
        if let Some(text) = places.needs(item, l) {
            return Err(text);
        }
    }
    let result = RefCell::new(Err(Fail::Denied));
    let items = std::slice::from_ref(item);
    // En la consola no se pide permiso: quien lo necesite abre una como administrador
    job::run(places, act, items, l, |_| None, &|step| {
        if let Step::Done(_, r) = step {
            *result.borrow_mut() = r;
        }
    });
    let kept = result.into_inner().map_err(|e| e.text(l))?;
    let mut text = done_text(install, &kept, l);
    if install {
        text = format!("{} {text}", item.version);
        if places.lacks_engine(item) {
            text += &format!(". {}", engine_text(l));
        }
    }
    Ok(text)
}

pub fn engine_text(l: Lang) -> &'static str {
    l.t(
        "Falta el plugin obs-shaderfilter, de Exeldro, para usarlos en OBS",
        "The obs-shaderfilter plugin, by Exeldro, is missing: OBS needs it to use them",
    )
}

fn list(index: &Index, places: &Places, l: Lang) -> ExitCode {
    let obs = match (places.obs.version, &places.obs.dir) {
        (_, None) => missing_obs(l).to_string(),
        (None, _) => "OBS ?".into(),
        (Some(v), _) => format!("OBS {}.{}.{}", v[0], v[1], v[2]),
    };
    println!("{obs}  {}", places.obs.plugins.display());
    println!("Shaders  {}", places.packs.dir.display());
    for item in &index.items {
        let (mark, have) = match places.state(item) {
            State::Missing => ("-", String::new()),
            State::Unknown => ("?", "?".into()),
            State::Outdated(v) => ("↑", v),
            State::Current(v) => ("=", v),
            State::Newer(v) => ("+", v),
            State::Legacy => ("!", l.t("copia vieja", "old copy").into()),
            State::Double(_) => ("!", l.t("dos copias", "two copies").into()),
        };
        println!("{mark} {:26}{:12}{}", item.id, have, item.version);
    }
    ExitCode::SUCCESS
}
