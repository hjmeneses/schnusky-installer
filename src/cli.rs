//! Lo mismo que la ventana, para la consola y las pruebas.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::i18n::Lang;
use crate::index::{self, Index, Item};
use crate::obs::{Obs, State};
use crate::ops;

pub const HELP: &str = "\
schnusky-installer                       abre la ventana / opens the window
schnusky-installer --list                qué hay y qué tienes / what there is and what you have
schnusky-installer --install a,b | all   instala o actualiza / installs or updates
schnusky-installer --remove a,b          quita, con respaldo / removes, keeping a backup

  --obs CARPETA     un OBS portátil / a portable OBS
  --index ARCHIVO   otra lista / another list
  --select a,b      los deja marcados en la ventana / ticks them in the window
  --lang es|en";

#[derive(Default)]
pub struct Args {
    pub list: bool,
    pub install: Vec<String>,
    pub remove: Vec<String>,
    pub select: Option<Vec<String>>,
    pub obs: Option<PathBuf>,
    pub index: Option<PathBuf>,
    pub lang: Option<Lang>,
    pub help: bool,
}

impl Args {
    pub fn is_console(&self) -> bool {
        self.list || self.help || !self.install.is_empty() || !self.remove.is_empty()
    }

    pub fn lang(&self) -> Lang {
        self.lang.unwrap_or_else(Lang::system)
    }

    /// La lista de `--index` o la que trae el programa.
    pub fn load_index(&self) -> Result<Index, String> {
        match &self.index {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                index::parse(&text)
            }
            None => Ok(index::embedded()),
        }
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
            "--select" => out.select = Some(ids(value()?)),
            "--obs" => out.obs = Some(value()?.into()),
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
    let (index, obs) = match (load(args), Obs::find(args.obs.as_deref())) {
        (Ok(index), Ok(obs)) => (index, obs),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if args.list {
        return list(&index, &obs, l);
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
                match act(&obs, item, install, l) {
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
    let newer = args.index.is_none().then(index::fetch).flatten();
    Ok(newer.unwrap_or(index))
}

fn act(obs: &Obs, item: &Item, install: bool, l: Lang) -> Result<String, String> {
    let state = obs.state(item);
    if !install {
        if !state.installed() {
            return Err(l.t("no está instalado", "not installed").into());
        }
        ops::remove(obs, item).map_err(|e| e.text(l))?;
        return Ok(l.t("quitado", "removed").into());
    }
    match state {
        State::Current(_) | State::Newer(_) => {
            Ok(l.t("ya está al día", "already up to date").into())
        }
        State::Legacy => Err(legacy_text(l).into()),
        _ if !obs.supports(item) => Err(needs_text(item, l)),
        _ => {
            ops::install(obs, item, |_| {}).map_err(|e| e.text(l))?;
            Ok(format!(
                "{} {}",
                l.t("instalado", "installed"),
                item.version
            ))
        }
    }
}

pub fn legacy_text(l: Lang) -> &'static str {
    l.t(
        "Hay una copia vieja en la carpeta de OBS. Quítala antes de instalar esta",
        "There is an old copy in the OBS folder. Remove it before installing this one",
    )
}

pub fn needs_text(item: &Item, l: Lang) -> String {
    format!("{} {}", l.t("Necesita OBS", "Needs OBS"), item.min_obs)
}

fn list(index: &Index, obs: &Obs, l: Lang) -> ExitCode {
    let version = obs
        .version
        .map_or("?".into(), |v| format!("{}.{}.{}", v[0], v[1], v[2]));
    println!("OBS {version}  {}", obs.plugins.display());
    for item in &index.items {
        let (mark, have) = match obs.state(item) {
            State::Missing => ("-", String::new()),
            State::Unknown => ("?", "?".into()),
            State::Outdated(v) => ("↑", v),
            State::Current(v) => ("=", v),
            State::Newer(v) => ("+", v),
            State::Legacy => ("!", l.t("copia vieja", "old copy").into()),
        };
        println!("{mark} {:26}{:12}{}", item.id, have, item.version);
    }
    ExitCode::SUCCESS
}
