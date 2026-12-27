//! Who has to make room for a game, and who must not be touched.

/// Voice, recording, music and shops: slower, they would be missed, or hand their own low place on to the game they start.
const ALWAYS: &[&str] = &[
    "smooth",
    "explorer",
    "discord",
    "discordptb",
    "discordcanary",
    "teamspeak",
    "ts3client_win64",
    "obs64",
    "obs32",
    "spotify",
    "nvidia overlay",
    "nvcontainer",
    "nvsphelper64",
    "radeonsoftware",
    "steam",
    "steamwebhelper",
    "epicgameslauncher",
    "epicwebhelper",
    "riotclientservices",
    "riotclientux",
    "battle.net",
    "agent",
    "eadesktop",
    "ealauncher",
    "eabackgroundservice",
    "origin",
    "upc",
    "ubisoftconnect",
    "uplaywebcore",
    "galaxyclient",
    "galaxyclient helper",
    "launcher",
    "rockstarservice",
    "socialclubhelper",
    "fivem",
    "playnite.desktopapp",
    "gamebar",
    "xboxpcapp",
];
/// Whatever watches over a game does not like to be looked at.
const GUARDS: &[&str] = &["anticheat", "anti-cheat", "beservice", "battleye", "vgtray", "vgc", "faceit", "easyanticheat", "esea", "gameguard", "xigncode"];

fn stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.strip_suffix(".exe").unwrap_or(name)
}
/// The folder all of a game lives in. `exe`: a full path in small letters.
pub fn home(exe: &str) -> &str {
    const SHOP: &str = "\\steamapps\\common\\";
    if let Some(i) = exe.find(SHOP) {
        let from = i + SHOP.len();
        return exe[from..].find('\\').map_or(exe, |n| &exe[..from + n + 1]);
    }
    exe.rfind('\\').map_or("", |n| &exe[..n + 1])
}
/// May this program get less of the processor while `game` runs? All paths in small letters; `keep`: names the user chose.
pub fn may_wait(exe: &str, game: &str, keep: &[String]) -> bool {
    let (name, home) = (stem(exe), home(game));
    // Without a path nobody can tell what it is.
    exe.contains('\\')
        && exe != game
        && !(home.len() > 3 && exe.starts_with(home))
        && !exe.contains(":\\windows\\")
        && !ALWAYS.contains(&name)
        && !GUARDS.iter().any(|g| exe.contains(g))
        && !keep.iter().any(|k| stem(&k.to_lowercase()) == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    const GAME: &str = r"d:\steam\steamapps\common\some game\bin\game.exe";
    #[test]
    fn a_game_and_what_belongs_to_it_are_left_alone() {
        assert_eq!(home(GAME), r"d:\steam\steamapps\common\some game\");
        for exe in [GAME, r"d:\steam\steamapps\common\some game\crash.exe", r"c:\windows\system32\ctfmon.exe", r"c:\program files\easyanticheat\x.exe", r"d:\steam\steam.exe", "game.exe"] {
            assert!(!may_wait(exe, GAME, &[]), "{exe}");
        }
        // Another game is not this one, and a game at the root of a disk does not own the disk.
        assert!(may_wait(r"d:\steam\steamapps\common\other\other.exe", GAME, &[]));
        assert!(may_wait(r"d:\tools\editor.exe", r"d:\game.exe", &[]));
    }
    #[test]
    fn the_user_can_keep_a_program_out_of_it() {
        let editor = r"c:\tools\editor.exe";
        assert!(may_wait(editor, GAME, &[]));
        assert!(!may_wait(editor, GAME, &["Editor.exe".into()]));
    }
}
