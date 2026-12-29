//! Los dos lugares donde se instala: la carpeta de plugins de OBS y la de los shaders.

use crate::i18n::Lang;
use crate::index::{Content, Item};
use crate::obs::{Obs, State};
use crate::ops::{self, Fail};
use crate::packs::{ENGINE, Packs};

#[derive(Clone)]
pub struct Places {
    pub obs: Obs,
    pub packs: Packs,
}

impl Places {
    pub fn state(&self, item: &Item) -> State {
        match item.content {
            Content::Plugin { .. } => self.obs.state(&item.id, &item.version),
            Content::Shaders { .. } => self.packs.state(&item.id, &item.version),
        }
    }

    pub fn can_install(&self, item: &Item, state: &State) -> bool {
        matches!(state, State::Missing | State::Unknown | State::Outdated(_))
            && self.needs(item, Lang::En).is_none()
            && (self.obs.dir.is_some() || !item.is_plugin())
    }

    /// La versión de OBS que pide, si la que hay es más vieja.
    pub fn needs(&self, item: &Item, l: Lang) -> Option<String> {
        match &item.content {
            Content::Plugin { min_obs, .. } if !self.obs.supports(min_obs) => {
                Some(format!("{} {min_obs}", l.t("Necesita OBS", "Needs OBS")))
            }
            _ => None,
        }
    }

    /// Los shaders se pueden instalar antes, pero sin este plugin OBS no los dibuja.
    pub fn lacks_engine(&self, item: &Item) -> bool {
        !item.is_plugin() && !self.obs.has(ENGINE)
    }

    /// Devuelve los archivos cambiados por la persona que se guardaron con otro nombre.
    pub fn install(
        &self,
        item: &Item,
        l: Lang,
        progress: impl FnMut(u64),
    ) -> Result<Vec<String>, Fail> {
        match &item.content {
            Content::Plugin { zip, .. } => {
                ops::install(&self.obs, item, zip, progress).map(|()| Vec::new())
            }
            Content::Shaders { files } => {
                self.packs
                    .install(item, files, l.t("mio", "mine"), progress)
            }
        }
    }

    /// Devuelve los archivos cambiados por la persona que se quedaron en su lugar.
    pub fn remove(&self, item: &Item) -> Result<Vec<String>, Fail> {
        match item.content {
            Content::Plugin { .. } => ops::remove(&self.obs, item).map(|()| Vec::new()),
            Content::Shaders { .. } => self.packs.remove(&item.id),
        }
    }
}

/// Lo que se muestra al terminar.
pub fn done_text(installed: bool, files: &[String], l: Lang) -> String {
    let files = files.join(", ");
    match (installed, files.is_empty()) {
        (true, true) => l.t("Listo", "Done").into(),
        (true, false) => format!(
            "{} {files}",
            l.t(
                "Listo. Lo que habías cambiado quedó como",
                "Done. What you had changed was kept as"
            )
        ),
        (false, true) => l.t("Quitado, con respaldo", "Removed, backup kept").into(),
        (false, false) => format!(
            "{} {files}",
            l.t(
                "Quitado, con respaldo. Se quedó lo que habías cambiado:",
                "Removed, backup kept. What you had changed is still there:"
            )
        ),
    }
}
