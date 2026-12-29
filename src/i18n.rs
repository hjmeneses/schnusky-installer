//! Español e inglés. Los dos textos van juntos donde se usan.

use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub fn system() -> Self {
        const SPANISH: u16 = 0x0a;
        let id = unsafe { GetUserDefaultUILanguage() };
        if id & 0x3ff == SPANISH {
            Lang::Es
        } else {
            Lang::En
        }
    }

    pub fn t<'a>(self, es: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Es => es,
            Lang::En => en,
        }
    }
}
