//! Where the app keeps its settings, going by the system.

use std::path::PathBuf;

/// Where the app keeps its settings, which is where `link.json` goes.
pub fn settings_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA").or_else(|| Some(std::env::home_dir()?.join("AppData").join("Roaming")))
    } else if cfg!(target_os = "macos") {
        Some(
            std::env::home_dir()?
                .join("Library")
                .join("Application Support"),
        )
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))
    };
    Some(base?.join(crate::files::settings::FOLDER))
}
