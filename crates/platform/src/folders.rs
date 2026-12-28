//! The user's folders, as the system names them.

use std::path::PathBuf;

#[cfg(windows)]
mod system {
    use super::PathBuf;
    use known_folders::{KnownFolder, get_known_folder_path};

    pub fn settings() -> Option<PathBuf> {
        get_known_folder_path(KnownFolder::RoamingAppData)
    }

    pub fn cache() -> Option<PathBuf> {
        get_known_folder_path(KnownFolder::LocalAppData)
    }

    pub fn documents() -> Option<PathBuf> {
        get_known_folder_path(KnownFolder::Documents)
    }

    pub fn pictures() -> Option<PathBuf> {
        get_known_folder_path(KnownFolder::Pictures)
    }
}

#[cfg(not(windows))]
mod system {
    use super::PathBuf;

    fn home() -> Option<PathBuf> {
        std::env::home_dir().filter(|h| h.is_absolute())
    }

    /// A folder a variable names, or its usual place in the home folder. (The XDG rules: only a whole path counts.)
    fn named(variable: &str, usual: &str) -> Option<PathBuf> {
        let own = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
        own.or_else(|| Some(home()?.join(usual)))
    }

    pub fn settings() -> Option<PathBuf> {
        if cfg!(target_os = "macos") {
            return Some(home()?.join("Library/Application Support"));
        }
        named("XDG_CONFIG_HOME", ".config")
    }

    pub fn cache() -> Option<PathBuf> {
        if cfg!(target_os = "macos") {
            return Some(home()?.join("Library/Caches"));
        }
        named("XDG_CACHE_HOME", ".cache")
    }

    fn listed(variable: &str, on_macos: &str) -> Option<PathBuf> {
        if cfg!(target_os = "macos") {
            return Some(home()?.join(on_macos));
        }
        let list = std::fs::read_to_string(settings()?.join("user-dirs.dirs")).ok()?;
        super::folder_in(&list, variable, &home()?)
    }

    pub fn documents() -> Option<PathBuf> {
        listed("XDG_DOCUMENTS_DIR", "Documents")
    }

    pub fn pictures() -> Option<PathBuf> {
        listed("XDG_PICTURES_DIR", "Pictures")
    }
}

pub use system::{cache, documents, pictures, settings};

/// A folder in the desktop's list of folders (`user-dirs.dirs`): `XDG_DOCUMENTS_DIR="$HOME/Documents"`. The home folder itself
/// means there is none.
#[cfg(any(not(windows), test))]
fn folder_in(list: &str, variable: &str, home: &std::path::Path) -> Option<PathBuf> {
    let value =
        |l: &str| Some(l.trim().strip_prefix(variable)?.strip_prefix("=\"")?.split_once('"')?.0.to_owned());
    let value = list.lines().rev().find_map(value)?;
    let dir = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(&value),
    };
    (dir.is_absolute() && dir != home).then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn documents_of_the_desktops_list() {
        let home = std::env::temp_dir();
        let of = |list: &str| folder_in(list, "XDG_DOCUMENTS_DIR", &home);
        assert_eq!(of("# a note\nXDG_DOCUMENTS_DIR=\"$HOME/Papers\"\n"), Some(home.join("Papers")));
        assert_eq!(of("XDG_DOCUMENTS_DIR=\"$HOME/\"\n"), None);
        assert_eq!(of("XDG_MUSIC_DIR=\"$HOME/Music\"\n"), None);
        let other = home.join("elsewhere");
        assert_eq!(of(&format!("XDG_DOCUMENTS_DIR=\"{}\"", other.display())), Some(other));
        assert_eq!(
            folder_in("XDG_DOCUMENTS_DIR=\"papers\"", "XDG_DOCUMENTS_DIR", Path::new("/home/x")),
            None
        );
    }

    #[test]
    fn the_users_folders_are_whole_paths() {
        for dir in [settings(), cache()] {
            assert!(dir.expect("a folder").is_absolute());
        }
    }
}
