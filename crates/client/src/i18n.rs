//! Interface strings in Brazilian Portuguese and English (Fluent).
//!
//! The catalogs live in `crates/client/locales/<language>/main.ftl` and are
//! embedded in the binary. Use the [`t!`](crate::t) macro:
//!
//! ```ignore
//! t!("menu-open");
//! t!("server-removed", name = name);
//! t!("status-servers", online = 2, total = 3);
//! ```
//!
//! The language comes from the choice saved in `client.toml` (`language`),
//! otherwise from the system; English is the default for any other language.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::atomic::{AtomicU8, Ordering},
};

use fluent_templates::{LanguageIdentifier, Loader, fluent_bundle::FluentValue, langid, static_loader};

static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        // without the bidi isolation marks (U+2068/U+2069): egui would draw
        // them as unknown characters
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    PtBr,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::PtBr, Lang::En];

    /// Code saved in `client.toml`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::PtBr => "pt-BR",
            Lang::En => "en",
        }
    }

    /// The language's name in itself (not translated).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::PtBr => "Português (Brasil)",
            Lang::En => "English",
        }
    }

    /// Accepts `pt-BR`, `pt_BR.UTF-8`, `pt`, `en-US`...; other languages → `None`.
    pub fn from_code(code: &str) -> Option<Lang> {
        let c = code.trim().to_ascii_lowercase();
        if c.starts_with("pt") {
            Some(Lang::PtBr)
        } else if c.starts_with("en") {
            Some(Lang::En)
        } else {
            None
        }
    }

    fn id(self) -> LanguageIdentifier {
        match self {
            Lang::PtBr => langid!("pt-BR"),
            Lang::En => langid!("en"),
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(1); // English until someone chooses

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        0 => Lang::PtBr,
        _ => Lang::En,
    }
}

/// System language (Portuguese for any Portuguese variant; otherwise English).
pub fn system() -> Lang {
    sys_locale::get_locale()
        .and_then(|l| Lang::from_code(&l))
        .unwrap_or(Lang::En)
}

/// Saved choice (`Some("pt-BR")`) or, without one, the system language.
pub fn resolve(saved: Option<&str>) -> Lang {
    saved.and_then(Lang::from_code).unwrap_or_else(system)
}

pub fn tr(key: &str) -> String {
    LOCALES.lookup(&current().id(), key)
}

pub fn tr_args(key: &str, args: Vec<(&'static str, FluentValue<'static>)>) -> String {
    let args: HashMap<Cow<'static, str>, FluentValue<'static>> =
        args.into_iter().map(|(k, v)| (Cow::Borrowed(k), v)).collect();
    LOCALES.lookup_with_args(&current().id(), key, &args)
}

/// Converts [`t!`](crate::t) arguments into Fluent values (numbers stay
/// numbers, so plurals work).
pub trait Arg {
    fn into_arg(self) -> FluentValue<'static>;
}

impl Arg for String {
    fn into_arg(self) -> FluentValue<'static> {
        FluentValue::from(self)
    }
}

impl Arg for &String {
    fn into_arg(self) -> FluentValue<'static> {
        FluentValue::from(self.clone())
    }
}

impl Arg for &str {
    fn into_arg(self) -> FluentValue<'static> {
        FluentValue::from(self.to_string())
    }
}

macro_rules! numeric_arg {
    ($($t:ty),*) => {$(
        impl Arg for $t {
            fn into_arg(self) -> FluentValue<'static> {
                FluentValue::from(self)
            }
        }
    )*};
}
numeric_arg!(u16, u32, u64, usize, i32, i64);

/// Translated text: `t!("key")` or `t!("key", name = value, ...)`.
#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::i18n::tr($key)
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::tr_args(
            $key,
            vec![$((stringify!($name), $crate::i18n::Arg::into_arg($value))),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key in one catalog exists in the other.
    #[test]
    fn catalogs_have_the_same_keys() {
        fn keys(src: &str) -> std::collections::BTreeSet<String> {
            src.lines()
                .filter(|l| !l.starts_with([' ', '#', '\t']) && l.contains(" ="))
                .map(|l| l.split(" =").next().unwrap().trim().to_string())
                .collect()
        }
        let pt = keys(include_str!("../locales/pt-BR/main.ftl"));
        let en = keys(include_str!("../locales/en/main.ftl"));
        assert!(!pt.is_empty());
        assert_eq!(
            pt.difference(&en).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "missing in en"
        );
        assert_eq!(
            en.difference(&pt).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "missing in pt-BR"
        );
    }

    #[test]
    fn translates_with_plurals_and_switches() {
        set(Lang::PtBr);
        assert_eq!(t!("menu-open"), "Abrir");
        assert_eq!(
            t!("status-servers", online = 1usize, total = 1usize),
            "1 de 1 servidor online"
        );
        assert_eq!(
            t!("status-servers", online = 2usize, total = 3usize),
            "2 de 3 servidores online"
        );
        assert_eq!(t!("server-removed", name = "prod"), "servidor “prod” removido");
        set(Lang::En);
        assert_eq!(t!("menu-open"), "Open");
        assert_eq!(t!("session-windows", windows = 1u32), "1 window");
        set(Lang::PtBr);
    }

    #[test]
    fn parses_codes() {
        assert_eq!(Lang::from_code("pt_BR.UTF-8"), Some(Lang::PtBr));
        assert_eq!(Lang::from_code("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_code("de-DE"), None);
        assert_eq!(resolve(Some("pt-BR")), Lang::PtBr);
    }
}
