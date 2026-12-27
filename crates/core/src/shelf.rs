//! Which of the installed things are games, and which of them are in the folder on the bar.
use crate::config::Bar;
use crate::date::Date;
use crate::search::fold;
use crate::store::ScreenTime;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// What starts it: an app id, a link of a shop, or a file.
    pub id: String,
    pub name: String,
    /// Where its picture comes from.
    pub icon: String,
    /// Its folder, if known.
    pub place: String,
    /// Windows once took it for a game, and nobody else says so.
    pub doubt: bool,
    /// Pictures its shop keeps on the disk: one that stands, one that lies.
    pub cover: String,
    pub hero: String,
    /// When its shop saw it last, in local time; 0 if it does not tell.
    pub played: i64,
}
impl Game {
    /// Does this window or program belong to it? `key`: an app id or a path.
    pub fn owns(&self, key: &str) -> bool {
        let place = self.place.trim_end_matches('\\');
        let inside = place.len() > 3 && key.get(..place.len()).is_some_and(|k| k.eq_ignore_ascii_case(place)) && key[place.len()..].starts_with('\\');
        !key.is_empty() && (inside || key.eq_ignore_ascii_case(&self.id))
    }
    /// How much it was played, from what the time at the screen says.
    pub fn time(&self, s: &ScreenTime, today: Date) -> Played {
        let mut p = Played { last: self.played, ..Default::default() };
        for i in 0..60 {
            let day = today.add(-i);
            let secs: i64 = s.days.get(&day.key()).into_iter().flatten().filter(|(k, _)| self.owns(k)).map(|(_, n)| n).sum();
            if secs > 0 {
                p.last = p.last.max(day.at(0));
                p.today += if i == 0 { secs } else { 0 };
                p.week += if i < 7 { secs } else { 0 };
            }
        }
        p.last = s.last.iter().filter(|(k, _)| self.owns(k)).map(|(_, t)| *t).fold(p.last, i64::max);
        p
    }
}
/// The series a game belongs to and its own title, if the name tells both.
pub fn series(name: &str) -> Option<(&str, &str)> {
    let (a, b) = [": ", " – ", " — ", " - "].iter().filter_map(|s| name.split_once(s)).min_by_key(|p| p.0.len())?;
    let (a, b) = (a.trim(), b.trim());
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Played {
    /// Seconds.
    pub today: i64,
    pub week: i64,
    /// Local time; 0 for never.
    pub last: i64,
}

/// One the user added by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Added {
    pub path: String,
    pub name: String,
}

impl Bar {
    /// A sure game is in the folder until it is taken out, a doubtful one only once it is put there.
    pub fn holds_game(&self, id: &str, doubt: bool) -> bool {
        self.games_changed.iter().any(|g| g == id) == doubt
    }
    pub fn toggle_game(&mut self, id: &str) {
        if self.games_changed.iter().any(|g| g == id) {
            self.games_changed.retain(|g| g != id);
        } else {
            self.games_changed.push(id.into());
        }
    }
    pub fn add_game(&mut self, path: String, name: String) {
        if !self.games_added.iter().any(|g| g.path.eq_ignore_ascii_case(&path)) {
            self.games_added.push(Added { path, name });
        }
    }
}

/// Programs in Steam's library that are no games, by their numbers.
const TOOLS: &[&str] = &["431960", "250820", "228980", "629520", "365670", "1905180", "1070560", "1391110", "1628350", "1493710", "993090", "388080"];
/// Folders next to the games of a shop.
const SHOPS: &[&str] = &["launcher", "riot client", "social club", "epic online services", "ea desktop", "directxredist"];
/// Games that say nothing about themselves, by the beginning of their names in the Start menu.
const NAMES: &[&str] = &["minecraft", "roblox player", "fivem", "redm", "tlauncher", "world of warcraft", "hearthstone", "diablo", "starcraft", "overwatch", "osu!", "genshin impact"];

/// Is this entry of the Start menu a game? `target` and `args`: what its shortcut starts.
pub fn is_game(id: &str, name: &str, target: &str, args: &str) -> bool {
    let name = name.to_lowercase();
    if ["uninstall", "desinstalar", "deinstall"].iter().any(|w| name.starts_with(w)) {
        return false;
    }
    if let Some(n) = id.strip_prefix("steam://rungameid/") {
        return !TOOLS.contains(&n) && !name.starts_with("proton ") && !name.starts_with("steam linux");
    }
    ["googleplaygames://launch", "com.epicgames.launcher://apps/", "uplay://launch"].iter().any(|s| id.starts_with(s) || target.starts_with(s))
        || args.contains("--launch-product=")
        || in_games(target)
        || NAMES.iter().any(|n| name.starts_with(n))
}
/// Is a program in a folder where games are kept?
pub fn in_games(exe: &str) -> bool {
    let exe = exe.to_lowercase().replace('/', "\\");
    let dirs: Vec<&str> = exe.split('\\').collect();
    // The last one is the program itself.
    let n = dirs.len().saturating_sub(1);
    (1..n).any(|i| {
        let d = dirs[i];
        let kept = matches!(d, "games" | "jogos" | "xboxgames" | "steamapps") || d.ends_with(" games") && d != "play games";
        kept && !dirs[i + 1..n].first().is_some_and(|next| SHOPS.contains(next))
    })
}

/// What Epic writes down about something it installed.
pub fn epic(json: &str) -> Option<Game> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let game = v["AppCategories"].as_array().is_some_and(|c| c.iter().any(|c| c == "games"));
    let extra = !text("MainGameAppName").is_empty() && text("MainGameAppName") != text("AppName");
    if !game || extra || text("AppName").is_empty() || text("DisplayName").is_empty() {
        return None;
    }
    let place = text("InstallLocation").replace('/', "\\");
    let which = [text("CatalogNamespace"), text("CatalogItemId"), text("AppName")].join("%3A");
    Some(Game {
        id: format!("com.epicgames.launcher://apps/{which}?action=launch&silent=true"),
        name: text("DisplayName").into(),
        icon: format!("{}\\{}", place.trim_end_matches('\\'), text("LaunchExecutable").replace('/', "\\")),
        place,
        ..Default::default()
    })
}

/// A name as it is compared: letters and digits only.
fn plain(name: &str) -> String {
    name.chars().flat_map(|c| fold(c).to_lowercase()).filter(|c| c.is_alphanumeric()).collect()
}
/// Each game once, by name. The first one to tell about a game wins.
pub fn tidy(all: Vec<Game>) -> Vec<Game> {
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<Game> = all.into_iter().filter(|g| !plain(&g.name).is_empty() && seen.insert(plain(&g.name))).collect();
    v.sort_by_cached_key(|g| plain(&g.name));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(id: &str, name: &str) -> Game {
        Game { id: id.into(), name: name.into(), ..Default::default() }
    }
    #[test]
    fn a_name_may_tell_the_series() {
        assert_eq!(series("The Legend of Zelda: Breath of the Wild"), Some(("The Legend of Zelda", "Breath of the Wild")));
        assert_eq!(series("Ratchet & Clank - Rift Apart: Demo"), Some(("Ratchet & Clank", "Rift Apart: Demo")));
        assert_eq!(series("Spider-Man 2"), None);
        assert_eq!(series("VA-11: "), None);
    }
    #[test]
    fn games_are_told_from_their_shops() {
        assert!(is_game("steam://rungameid/2357570", "Overwatch®", "", ""));
        assert!(!is_game("steam://rungameid/431960", "Wallpaper Engine", "", ""));
        assert!(is_game("googleplaygames://launch/?id=a", "A", "", ""));
        assert!(is_game("x", "VALORANT", r"C:\Riot Games\Riot Client\RiotClientServices.exe", "--launch-product=valorant --launch-patchline=live"));
        assert!(!is_game("x", "Riot Client", r"C:\Riot Games\Riot Client\RiotClientServices.exe", ""));
        assert!(is_game("x", "Raft", r"D:\Games\Raft\Raft.exe", ""));
        assert!(is_game("x", "Raft", r"D:\Games\Raft.exe", ""));
        assert!(!is_game("x", "Uninstall Raft", r"D:\Games\Raft\unins000.exe", ""));
        assert!(!is_game("x", "Rockstar Games Launcher", r"C:\Program Files\Rockstar Games\Launcher\LauncherPatcher.exe", ""));
        assert!(!is_game("x", "Google Play Games", r"C:\Program Files\Google\Play Games\Bootstrapper.exe", ""));
        assert!(!is_game("x", "Editor", r"C:\Tools\editor.exe", ""));
        assert!(!is_game("", "", "", ""));
    }
    #[test]
    fn reads_what_epic_writes() {
        let j = r#"{"DisplayName":"Knots","AppName":"abc","CatalogNamespace":"ns","CatalogItemId":"it","MainGameAppName":"abc","AppCategories":["public","games"],"LaunchExecutable":"Bin/knots.exe","InstallLocation":"D:\\Epic/Knots"}"#;
        let g = epic(j).unwrap();
        assert_eq!((g.id.as_str(), g.icon.as_str()), ("com.epicgames.launcher://apps/ns%3Ait%3Aabc?action=launch&silent=true", r"D:\Epic\Knots\Bin\knots.exe"));
        assert!(epic(&j.replace(r#""MainGameAppName":"abc""#, r#""MainGameAppName":"other""#)).is_none());
        assert!(epic(&j.replace("games", "software")).is_none());
        assert!(epic("[").is_none());
    }
    #[test]
    fn time_goes_to_the_game_it_was_spent_in() {
        let g = Game { place: r"E:\Games\Raft".into(), ..game("steam://rungameid/1", "Raft") };
        assert!(g.owns(r"e:\games\raft\bin\raft.exe") && g.owns("steam://rungameid/1"));
        assert!(!g.owns(r"E:\Games\Raft 2\raft.exe") && !g.owns("") && !game("", "").owns(""));
        let day = Date::new(2026, 12, 27);
        let mut s = ScreenTime::default();
        s.add(day, "steam://rungameid/1", 60);
        s.add(day.add(-2), r"E:\Games\Raft\raft.exe", 100);
        s.add(day.add(-9), r"E:\Games\Raft\raft.exe", 1000);
        s.add(day, "Notes", 500);
        assert_eq!(g.time(&s, day), Played { today: 60, week: 160, last: day.at(0) });
        s.last.insert("steam://rungameid/1".into(), day.at(90));
        assert_eq!(g.time(&s, day).last, day.at(90));
        assert_eq!(game("x", "X").time(&s, day), Played::default());
    }
    #[test]
    fn each_game_is_listed_once() {
        let v = tidy(vec![game("a", "Zebra"), game("b", "EA SPORTS FC™ 27"), game("c", "EA Sports FC 27"), game("d", "®")]);
        assert_eq!(v.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    }
    #[test]
    fn the_folder_holds_what_was_chosen() {
        let mut b = Bar::default();
        assert!(b.holds_game("a", false) && !b.holds_game("b", true));
        b.toggle_game("a");
        b.toggle_game("b");
        assert!(!b.holds_game("a", false) && b.holds_game("b", true));
        b.toggle_game("a");
        assert!(b.holds_game("a", false));
        b.add_game(r"C:\x.exe".into(), "X".into());
        b.add_game(r"c:\X.exe".into(), "X".into());
        assert_eq!(b.games_added.len(), 1);
    }
}
