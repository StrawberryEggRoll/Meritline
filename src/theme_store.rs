//! Theme files on disk, in the data folder's `themes` folder. Import a theme by copying its
//! file there. The selection (a file name without .ini, or none for the built-in theme) is a
//! preference: the runtime keeps it with the others (settings::load_theme / save_theme).
//!
//! The active file reloads when it changes, so a theme can be edited while the game runs.
use crate::theme::{Theme, MAX_BYTES};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const EXTENSION: &str = "ini";
const MAX_THEMES: usize = 64;

pub fn folder(data: &Path) -> PathBuf {
    data.join("themes")
}

/// A theme file's text: at most `MAX_BYTES`, invalid UTF-8 replaced.
pub fn read(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "larger than 64 KiB"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn theme_files(data: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(folder(data)).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let path = e.path();
            if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION)) { return None; }
            Some((path.file_stem()?.to_str()?.to_owned(), path))
        })
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found.truncate(MAX_THEMES);
    found
}

/// Names of the theme files, sorted the way the Theme setting cycles through them.
pub fn available(data: &Path) -> Vec<String> {
    theme_files(data).into_iter().map(|(name, _)| name).collect()
}

fn find(data: &Path, name: &str) -> Option<PathBuf> {
    theme_files(data).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, p)| p)
}

/// The selected file's modification time and size: when this changes, reload.
type Stamp = Option<(SystemTime, u64)>;

/// The active theme, kept in step with the files.
pub struct Themes {
    data: PathBuf,
    /// The selected theme file's name; `None` for the built-in theme. A selected file that is
    /// missing or unreadable shows the built-in theme, and is used again once it is back.
    selection: Option<String>,
    theme: Theme,
    /// The loaded theme file's name; `None` for the built-in theme.
    name: Option<String>,
    stamp: Stamp,
}

impl Themes {
    pub fn open(data: &Path, selection: Option<String>) -> Themes {
        let mut themes = Themes { data: data.to_owned(), selection, theme: Theme::builtin(), name: None, stamp: None };
        themes.reload();
        themes
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The active theme file's name, or `None` for the built-in theme.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The selection, for saving with the preferences.
    pub fn selection(&self) -> Option<&str> {
        self.selection.as_deref()
    }

    fn stamp(&self) -> Stamp {
        self.selection.as_deref().and_then(|n| find(&self.data, n)).and_then(|p| std::fs::metadata(p).ok())
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
    }

    /// Reloads when the selected file changed, appeared or went away; true if it did.
    pub fn refresh(&mut self) -> bool {
        if self.stamp() == self.stamp {
            return false;
        }
        self.reload();
        true
    }

    fn log_line(msg: &str) {
        #[cfg(windows)]
        crate::runtime::log(msg);
        #[cfg(not(windows))]
        crate::linux_runtime::log(msg);
    }

    fn reload(&mut self) {
        self.stamp = self.stamp();
        let loaded = self.selection.as_deref().and_then(|name| {
            let Some(path) = find(&self.data, name) else {
                Self::log_line(&format!("theme: \"{name}\" is not in {}; using the built-in theme", folder(&self.data).display()));
                return None;
            };
            match read(&path) {
                Ok(text) => {
                    let parsed = Theme::parse(&text);
                    for w in parsed.warnings.iter().take(20) {
                        Self::log_line(&format!("theme {name}: {w}"));
                    }
                    Some((parsed.theme, name.to_owned(), path))
                }
                Err(e) => {
                    Self::log_line(&format!("theme: cannot read {}: {e}; using the built-in theme", path.display()));
                    None
                }
            }
        });
        match loaded {
            Some((theme, name, path)) => {
                Self::log_line(&format!("theme: {} from {}", theme.name, path.display()));
                (self.theme, self.name) = (theme, Some(name));
            }
            None => {
                self.theme = Theme::builtin();
                self.name = None;
                Self::log_line(&format!("theme: {} (built-in)", self.theme.name));
            }
        }
    }

    /// The active theme's place in the list that the Theme setting steps through (the built-in
    /// theme, then each file in name order) and the length of that list.
    pub fn position(&self) -> (usize, usize) {
        let names = available(&self.data);
        let at = self.name.as_deref().and_then(|n| names.iter().position(|x| x.eq_ignore_ascii_case(n))).map_or(0, |i| i + 1);
        (at, names.len() + 1)
    }

    /// Selects the theme `delta` places away in that list, wrapping around.
    pub fn step(&mut self, delta: i32) {
        let names = available(&self.data);
        // Use one snapshot: a theme file may be added or removed during navigation.
        let at = self.name.as_deref().and_then(|n| names.iter().position(|x| x.eq_ignore_ascii_case(n))).map_or(0, |i| i + 1);
        let next = (at as i32 + delta).rem_euclid(names.len() as i32 + 1) as usize;
        self.select(next.checked_sub(1).and_then(|i| names.get(i).cloned()));
    }

    /// Selects a theme file by name, or the built-in theme with `None`.
    pub fn select(&mut self, name: Option<String>) {
        self.selection = name;
        self.reload();
    }

}

/// The shipped theme files, as (file name without .ini, text). Classic is not here: it is built in.
/// Each file has every key with its comment, so it is also a starting point for a new theme.
pub const SHIPPED: [(&str, &str); 2] = [
    ("dusk", include_str!("../themes/dusk.ini")),
    ("midnight", include_str!("../themes/midnight.ini")),
];

/// Creates the themes folder and adds missing shipped presets.
/// Never overwrites an existing file. Returns the folder.
pub fn prepare_folder(data: &Path) -> io::Result<PathBuf> {
    let dir = folder(data);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in SHIPPED {
        if find(data, name).is_some() { continue; }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{name}.{EXTENSION}"))) {
            Ok(mut f) => f.write_all(text.as_bytes())?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> TempDir {
            let p = std::env::temp_dir().join(format!("meritline-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(folder(&p)).unwrap();
            TempDir(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn prepare_folder_adds_the_shipped_themes_once() {
        let tmp = TempDir::new("prepare");
        let data = &tmp.0.join("new");
        assert_eq!(prepare_folder(data).unwrap(), folder(data));
        assert_eq!(available(data), ["dusk", "midnight"]);
        for (name, text) in SHIPPED {
            let parsed = Theme::parse(&read(&folder(data).join(format!("{name}.ini"))).unwrap());
            assert!(parsed.warnings.is_empty() && parsed.missing.is_empty(), "{name}");
            assert_eq!(parsed.theme, Theme::parse(text).theme);
        }
        // Edited presets are preserved; a missing shipped preset is restored.
        std::fs::write(folder(data).join("dusk.ini"), "[theme]\nname = Mine\n").unwrap();
        std::fs::remove_file(folder(data).join("midnight.ini")).unwrap();
        prepare_folder(data).unwrap();
        assert_eq!(available(data), ["dusk", "midnight"]);
        assert_eq!(read(&folder(data).join("dusk.ini")).unwrap(), "[theme]\nname = Mine\n");
    }

    #[test]
    fn select_cycle_and_reload() {
        let tmp = TempDir::new("themes");
        let data = &tmp.0;
        let mut themes = Themes::open(data, None);
        assert_eq!((themes.name(), themes.theme()), (None, &Theme::builtin()));
        assert_eq!(themes.position(), (0, 1));

        for name in ["dusk", "dusk-2"] {
            std::fs::write(folder(data).join(format!("{name}.ini")), include_str!("../themes/dusk.ini")).unwrap();
        }
        std::fs::write(folder(data).join("Classic.INI"), include_str!("../themes/classic.ini")).unwrap();
        std::fs::write(folder(data).join("notes.txt"), "not a theme").unwrap();
        assert_eq!(available(data), ["Classic", "dusk", "dusk-2"]);

        // Step: built-in -> Classic -> dusk -> dusk-2 -> built-in, and back.
        themes.step(1);
        assert_eq!((themes.name(), themes.selection(), themes.theme().name.as_str()), (Some("Classic"), Some("Classic"), "Classic"));
        assert_eq!(themes.position(), (1, 4));
        assert!(!themes.refresh());
        for expected in [Some("dusk"), Some("dusk-2"), None] {
            themes.step(1);
            assert_eq!(themes.name(), expected);
        }
        themes.step(-1);
        assert_eq!(themes.name(), Some("dusk-2"));

        // Saving the active file reloads it.
        std::fs::write(folder(data).join("dusk-2.ini"), "[theme]\nname = Edited\n[panel]\naccent = #ff0000\n").unwrap();
        assert!(themes.refresh());
        assert_eq!(themes.theme().name, "Edited");
        assert_eq!(themes.theme().panel.accent, crate::theme::Color::parse("#f00").unwrap());

        // A selected file that disappears shows the built-in theme and keeps the selection,
        // so the theme comes back with the file.
        let edited = std::fs::read(folder(data).join("dusk-2.ini")).unwrap();
        std::fs::remove_file(folder(data).join("dusk-2.ini")).unwrap();
        assert!(themes.refresh());
        assert_eq!((themes.name(), themes.selection(), themes.theme()), (None, Some("dusk-2"), &Theme::builtin()));
        std::fs::write(folder(data).join("dusk-2.ini"), edited).unwrap();
        assert!(themes.refresh());
        assert_eq!(themes.theme().name, "Edited");

        // An unknown selection is the built-in theme; the next step is the first file.
        let mut other = Themes::open(data, Some("missing".into()));
        assert_eq!((other.name(), other.position()), (None, (0, 4)));
        other.step(1);
        assert_eq!(other.name(), Some("Classic"));
        other.select(None);
        assert_eq!((other.name(), other.selection()), (None, None));
    }

    #[test]
    fn oversized_files_are_not_read() {
        let tmp = TempDir::new("oversized");
        let path = folder(&tmp.0).join("big.ini");
        std::fs::write(&path, vec![b'#'; MAX_BYTES + 1]).unwrap();
        assert!(read(&path).is_err());
        std::fs::write(&path, vec![b'#'; MAX_BYTES]).unwrap();
        assert!(read(&path).is_ok());
    }
}
