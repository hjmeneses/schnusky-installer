//! Instalar o quitar varias cosas de una vez.
//!
//! Primero se baja y comprueba todo. Si algo pide permiso de administrador se pide una sola vez, y solo
//! para sacar lo que estorba. Lo nuevo siempre se pone sin ese permiso.

use crate::i18n::Lang;
use crate::index::{Content, Item};
use crate::ops::{self, Fail, Staged};
use crate::place::Places;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Install,
    Remove,
}

pub enum Step {
    /// Qué se está bajando y cuántos bytes van en total.
    Download(String, u64),
    /// Windows está preguntando si se da permiso.
    Admin,
    Placing,
    /// Con los archivos de la persona que se conservaron.
    Done(String, Result<Vec<String>, Fail>),
}

/// `elevate` saca esos plugins con permiso de administrador (`ops::clear`) y devuelve su código de salida, o
/// `None` si la persona no dio permiso.
pub fn run(
    places: &Places,
    act: Act,
    items: &[Item],
    l: Lang,
    elevate: impl FnOnce(&[&str]) -> Option<u32>,
    say: &dyn Fn(Step),
) {
    let obs = &places.obs;
    let done = |item: &Item, result| say(Step::Done(item.id.clone(), result));
    let mut before = 0;
    let mut ready: Vec<(&Item, Option<Staged>)> = Vec::new();
    for item in items {
        let progress = |bytes| say(Step::Download(item.id.clone(), before + bytes));
        progress(0);
        match (&item.content, act) {
            (Content::Plugin { zip, .. }, Act::Install) => {
                match ops::stage(obs, item, zip, progress) {
                    Ok(staged) => ready.push((item, Some(staged))),
                    Err(e) => done(item, Err(e)),
                }
            }
            (Content::Plugin { .. }, Act::Remove) => ready.push((item, None)),
            (Content::Shaders { files }, Act::Install) => {
                let mine = l.t("mio", "mine");
                done(item, places.packs.install(item, files, mine, progress));
            }
            (Content::Shaders { .. }, Act::Remove) => done(item, places.packs.remove(&item.id)),
        }
        before += item.size();
    }

    let mut locked = Vec::new();
    ready.retain(|(item, _)| {
        if !places.needs_admin(item) {
            return true;
        }
        match ops::back_up_all(obs, &item.id) {
            Ok(()) => {
                locked.push(item.id.as_str());
                true
            }
            Err(e) => {
                done(item, Err(e));
                false
            }
        }
    });
    if !locked.is_empty() {
        say(Step::Admin);
        let code = elevate(&locked);
        ready.retain(|(item, _)| {
            let still = places.needs_admin(item);
            if still {
                done(item, Err(code.map_or(Fail::Denied, Fail::from_code)));
            }
            !still
        });
    }

    say(Step::Placing);
    for (item, staged) in &ready {
        let result = match staged {
            Some(staged) => staged.place(obs),
            None => ops::remove(obs, &item.id),
        };
        done(item, result.map(|()| Vec::new()));
    }
}
