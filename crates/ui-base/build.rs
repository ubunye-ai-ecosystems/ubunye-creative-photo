//! Embeds the craft-i18n interface catalogs. Nothing is read at run time.
//!
//! - `CRAFT_I18N_DIR`, a craft-i18n checkout (storytold/craft-i18n, at the SHA in
//!   `craft-i18n.rev`): `craft_i18n.rs` holds `CRAFT_I18N`, one (locale, shared catalog, PhotoCraft
//!   catalog) entry per locale that has a `photocraft.tsv`, embedded raw. Unset, or not a checkout
//!   (a warning), it is empty and the interface is English only; with `CRAFT_I18N_REQUIRED=1` (CI
//!   and releases) that is an error instead. Recipe: craft-i18n's `docs/integration.md`.

use std::fmt::Write as _;

fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("craft_i18n.rs");
    if let Err(e) = std::fs::write(&out, craft_i18n()) {
        println!("cargo::error=writing {}: {e}", out.display());
    }
}

/// The catalog this app reads in each locale: `locales/<locale>/photocraft.tsv`.
const APP_CATALOG: &str = "photocraft.tsv";

/// `CRAFT_I18N` from `CRAFT_I18N_DIR`: the `Embedded` list the craft-i18n crate reads.
fn craft_i18n() -> String {
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_DIR");
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_REQUIRED");
    let required = std::env::var("CRAFT_I18N_REQUIRED").is_ok_and(|v| v.trim() == "1");
    let entries = match std::env::var_os("CRAFT_I18N_DIR").filter(|d| !d.is_empty()) {
        // Not canonicalized: on Windows that gives `\\?\C:\…`, which `include_str!` can't read.
        Some(dir) => match locales(&std::path::PathBuf::from(dir).join("locales")) {
            Ok(entries) => entries,
            Err(e) => {
                let level = if required { "error" } else { "warning" };
                println!("cargo::{level}=CRAFT_I18N_DIR: {e}; the interface is English only");
                Vec::new()
            }
        },
        None => {
            if required {
                println!("cargo::error=CRAFT_I18N_REQUIRED=1 but CRAFT_I18N_DIR is unset: a release must embed the translations");
            }
            Vec::new()
        }
    };
    let mut o = String::from("/// (locale, shared catalog, Ubunye Photo's catalog), one entry per locale; `\"\"` for a missing file.\n");
    o.push_str("pub static CRAFT_I18N: &craft_i18n::Embedded = &[\n");
    for (code, shared, app) in entries {
        // `{:?}` escapes the path (Windows backslashes) as a Rust string literal.
        let shared = shared.map_or_else(|| "\"\"".to_string(), |p| format!("include_str!({p:?})"));
        let _ = writeln!(o, "    ({code:?}, {shared}, include_str!({app:?})),");
    }
    o.push_str("];\n");
    o
}

/// One embedded locale: its code, its `common.tsv` if it has one, and its PhotoCraft catalog.
type Locale = (String, Option<std::path::PathBuf>, std::path::PathBuf);

/// Every locale under `dir` with PhotoCraft's catalog, by code. An error when `dir` isn't a
/// craft-i18n `locales/` directory.
fn locales(dir: &std::path::Path) -> Result<Vec<Locale>, String> {
    // Build scripts run in the crate's directory and `include_str!` resolves against the
    // generated file, so a relative path would mean two different places.
    if !dir.is_absolute() {
        return Err(format!("{} is not an absolute path", dir.display()));
    }
    // Before read_dir, so a checkout that appears later reruns the script.
    println!("cargo::rerun-if-changed={}", dir.display());
    let list = std::fs::read_dir(dir).map_err(|e| format!("{} is not a craft-i18n checkout ({e})", dir.display()))?;
    let mut out = Vec::new();
    for entry in list.flatten() {
        let path = entry.path();
        let Some(code) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        let app = path.join(APP_CATALOG);
        if !app.is_file() {
            continue;
        }
        println!("cargo::rerun-if-changed={}", app.display());
        let shared = Some(path.join("common.tsv")).filter(|p| p.is_file());
        if let Some(p) = &shared {
            println!("cargo::rerun-if-changed={}", p.display());
        }
        out.push((code.clone(), shared, ubunye_catalog(&code, &app)));
    }
    if out.is_empty() {
        return Err(format!("{} has no locale with a {APP_CATALOG}", dir.display()));
    }
    out.sort();
    Ok(out)
}

// Modified by Ubunye AI Ecosystems, 2026: the craft-i18n catalogs say "PhotoCraft" and know none of
// our own strings, so each locale's PhotoCraft catalog is branded and given Ubunye's overlay rows
// (ubunye/i18n/overlay/<code>.tsv, written by ubunye/brand/apply.py) before it is embedded.

/// Phrases (lower case) whose rows keep "PhotoCraft": credits and fixtures (apply.py's KEEP_LINE).
const KEEP_NAME: [&str; 11] = [
    "based on photocraft",
    "upstream photocraft",
    "photocraft authors",
    "photocraft contributors",
    "photocraft team",
    ".photocraft-face-",
    "photocraft studio cmyk",
    "photocraft coated cmyk",
    "photocraft projects",
    "photocraft transform preview",
    "deflate-compressed photocraft",
];

/// The upstream product name, written in two pieces so the brand script (which rewrites that word
/// in string literals) leaves it alone.
const UPSTREAM_NAME: &str = concat!("Photo", "Craft");

/// `text` with the product name "PhotoCraft" (a whole word, not after a dot) replaced by `name`.
fn rename_product(text: &str, name: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut prev: Option<char> = None;
    while let Some(at) = rest.find(UPSTREAM_NAME) {
        let (before, after) = rest.split_at(at);
        let after = after.get(UPSTREAM_NAME.len()..).unwrap_or_default();
        let before_char = before.chars().last().or(prev);
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let whole = !before_char.is_some_and(|c| word(c) || c == '.') && !after.chars().next().is_some_and(word);
        out.push_str(before);
        out.push_str(if whole { name } else { UPSTREAM_NAME });
        prev = Some('t');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// One catalog row (`<tab>source<tab>translation`) with the product name replaced, unless it is a credit.
fn brand_row(line: &str, name: &str) -> String {
    let cols: Vec<&str> = line.split('\t').collect();
    let keep = cols.get(1).is_some_and(|source| {
        let lower = source.to_lowercase();
        KEEP_NAME.iter().any(|k| lower.contains(k))
    });
    if line.starts_with('#') || cols.len() != 3 || keep {
        return line.to_string();
    }
    cols.iter().map(|c| rename_product(c, name)).collect::<Vec<_>>().join("\t")
}

/// The product name from ubunye/brand.toml.
fn product_name() -> Option<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ubunye/brand.toml");
    println!("cargo::rerun-if-changed={}", path.display());
    let table = std::fs::read_to_string(&path).ok()?.parse::<toml::Table>().ok()?;
    table.get("product")?.get("name")?.as_str().map(str::to_string)
}

/// `app` (a craft-i18n PhotoCraft catalog) branded for Ubunye, plus our overlay rows, written under
/// `OUT_DIR`; the original path if that fails (the catalog is then used as it is).
fn ubunye_catalog(code: &str, app: &std::path::Path) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ubunye/i18n/overlay");
    // A locale without rows of its own gets our strings in English (`_default.tsv`).
    let own = dir.join(format!("{code}.tsv"));
    let overlay = if own.is_file() { own } else { dir.join("_default.tsv") };
    println!("cargo::rerun-if-changed={}", dir.display());
    let Some(name) = product_name() else {
        println!("cargo::warning=ubunye/brand.toml has no product name; the catalogs keep \"Ubunye Photo\"");
        return app.to_path_buf();
    };
    let Ok(text) = std::fs::read_to_string(app) else { return app.to_path_buf() };
    let mut out: String = text.lines().map(|l| brand_row(l, &name)).collect::<Vec<_>>().join("\n");
    out.push('\n');
    out.push_str(&std::fs::read_to_string(&overlay).unwrap_or_default());
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("i18n").join(code);
    let target = dir.join(APP_CATALOG);
    match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&target, out)) {
        Ok(()) => target,
        Err(e) => {
            println!("cargo::warning=writing {}: {e}", target.display());
            app.to_path_buf()
        }
    }
}
