//! The games on this computer, as far as their shops and Windows tell.
use crate::apps::{self, App};
use crate::util::{file_stem, reg_keys, reg_text};
use smooth_core::shelf::{self, Game};
use std::path::Path;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// `installed`: the apps, with the games of Steam. Slow; runs on a worker thread.
pub fn find(installed: &[App]) -> Vec<Game> {
    let mut v = vec![];
    for a in installed {
        // A shortcut that shares its program with another one has lost its target.
        let (target, args) = if a.id.contains("://") || a.id.contains('!') { Default::default() } else { apps::behind(&a.id) };
        let xbox =
            a.id.contains('!') && !a.place.is_empty() && !a.id.starts_with("Microsoft.Gaming") && !a.id.starts_with("Microsoft.Xbox") && Path::new(&a.place).join("MicrosoftGame.config").is_file();
        if xbox || shelf::is_game(&a.id, &a.name, &target, &args) {
            v.push(Game { id: a.id.clone(), name: a.name.clone(), icon: a.id.clone(), place: a.place.clone(), doubt: false });
        }
    }
    v.extend(epic());
    v.extend(gog());
    v.extend(ubisoft());
    // Last, so that whoever knows more about a game comes first.
    v.extend(seen_by_windows());
    // Shortcuts and lists can outlive the shop that would start the game.
    v.retain(|g| g.id.split_once("://").is_none_or(|(scheme, _)| crate::util::handles(scheme)));
    shelf::tidy(v)
}

fn epic() -> Vec<Game> {
    let dir = std::env::var("ProgramData").unwrap_or_default() + r"\Epic\EpicGamesLauncher\Data\Manifests";
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "item"));
    files.filter_map(|p| shelf::epic(&std::fs::read_to_string(p).ok()?)).collect()
}
fn gog() -> Vec<Game> {
    const LIST: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let read = |k: String| {
        let text = |v| reg_text(HKEY_LOCAL_MACHINE, &format!("{LIST}\\{k}"), v).unwrap_or_default();
        let exe = text("exe");
        // An extra needs the game it belongs to.
        (text("dependsOn").is_empty() && Path::new(&exe).is_file()).then(|| Game { id: exe.clone(), name: text("gameName"), icon: exe.clone(), place: text("path"), doubt: false })
    };
    reg_keys(HKEY_LOCAL_MACHINE, LIST).into_iter().filter_map(read).collect()
}
fn ubisoft() -> Vec<Game> {
    const LIST: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    let read = |k: String| {
        let place = reg_text(HKEY_LOCAL_MACHINE, &format!("{LIST}\\{k}"), "InstallDir")?.replace('/', "\\");
        if !Path::new(&place).is_dir() {
            return None;
        }
        let about = format!(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Uplay Install {k}");
        let text = |v| reg_text(HKEY_LOCAL_MACHINE, &about, v).filter(|t| !t.is_empty());
        let name = text("DisplayName").or_else(|| Some(Path::new(&place).file_name()?.to_string_lossy().into_owned()))?;
        Some(Game { id: format!("uplay://launch/{k}/0"), name, icon: text("DisplayIcon").unwrap_or_default(), place, doubt: false })
    };
    reg_keys(HKEY_LOCAL_MACHINE, LIST).into_iter().filter_map(read).collect()
}
/// What the Game Bar has taken for a game. It is often right, and keeps many that are gone.
fn seen_by_windows() -> Vec<Game> {
    const LIST: &str = r"System\GameConfigStore\Children";
    let read = |k: String| {
        let exe = reg_text(HKEY_CURRENT_USER, &format!("{LIST}\\{k}"), "MatchedExeFullPath")?;
        let low = exe.to_lowercase();
        // These are listed by their shops, or are only what a game runs in.
        let known = ["\\steamapps\\", "\\riot games\\", "\\play games\\", "\\java", "robloxstudio"].iter().any(|p| low.contains(p));
        (!known && Path::new(&exe).is_file()).then(|| Game {
            name: crate::wins::describe(&exe),
            icon: exe.clone(),
            place: Path::new(&exe).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            id: exe,
            doubt: true,
        })
    };
    reg_keys(HKEY_CURRENT_USER, LIST).into_iter().filter_map(read).collect()
}

/// What to call a game that was picked as a file.
pub fn name(path: &str) -> String {
    if path.to_lowercase().ends_with(".exe") {
        crate::wins::describe(path)
    } else {
        file_stem(path)
    }
}
