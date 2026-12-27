//! Going back and forth between two outputs with one click.

/// One of the two outputs; the name is kept to say which one is missing.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Output {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Which two is not known yet.
    Choose,
    /// It is not plugged in.
    Missing(String),
    To(String),
}

/// Where a click leads. `present`: the outputs Windows has right now.
pub fn next(pair: &[Output], now: &str, present: &[&str]) -> Next {
    let [a, b] = pair else { return Next::Choose };
    let to = if a.id == now { b } else { a };
    if present.contains(&to.id.as_str()) {
        Next::To(to.id.clone())
    } else {
        Next::Missing(to.name.clone())
    }
}

/// The two when nobody has chosen them: what plays now and the only output of the other kind, a headset or not.
/// `present`: each output, and whether it is worn on the head.
pub fn guess(now: &str, present: &[(Output, bool)]) -> Option<Vec<Output>> {
    let (a, head) = present.iter().find(|(o, _)| o.id == now)?;
    let mut other = present.iter().filter(|(_, h)| h != head);
    let (b, _) = other.next()?;
    other.next().is_none().then(|| vec![a.clone(), b.clone()])
}

/// Add an output to the two, or take it out. The one added first makes room.
pub fn toggle(pair: &mut Vec<Output>, o: Output) {
    if pair.iter().any(|p| p.id == o.id) {
        pair.retain(|p| p.id != o.id);
    } else {
        pair.push(o);
        if pair.len() > 2 {
            pair.remove(0);
        }
    }
}

/// Is this the program a player belongs to? `app`: its name in the media controls, or a full path.
pub fn plays(app: &str, exe: &str) -> bool {
    let (app, exe) = (app.to_lowercase(), exe.to_lowercase());
    let name = exe.rsplit('\\').next().unwrap_or("");
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    if app.contains(":\\") {
        return app == exe;
    }
    stem.len() > 2 && app.contains(stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn o(id: &str) -> Output {
        Output { id: id.into(), name: format!("name {id}") }
    }
    #[test]
    fn one_click_goes_to_the_other() {
        let pair = [o("desk"), o("head")];
        let all = ["desk", "head", "tv"];
        assert_eq!(next(&pair, "desk", &all), Next::To("head".into()));
        assert_eq!(next(&pair, "head", &all), Next::To("desk".into()));
        assert_eq!(next(&pair, "tv", &all), Next::To("desk".into()));
        assert_eq!(next(&pair, "desk", &["desk"]), Next::Missing("name head".into()));
        assert_eq!(next(&pair[..1], "desk", &all), Next::Choose);
    }
    #[test]
    fn the_two_can_be_guessed() {
        let all = [(o("desk"), false), (o("voice"), true), (o("game"), true)];
        assert_eq!(guess("voice", &all), Some(vec![o("voice"), o("desk")]));
        assert_eq!(guess("desk", &all), None, "which of the two headsets is not known");
        assert_eq!(guess("desk", &all[..2]), Some(vec![o("desk"), o("voice")]));
        assert_eq!(guess("voice", &all[1..]), None);
        assert_eq!(guess("gone", &all), None);
    }
    #[test]
    fn a_player_and_its_program() {
        let exe = r"C:\Program Files\Spotify\Spotify.exe";
        assert!(plays("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", exe) && plays("Spotify.exe", exe) && plays(&exe.to_uppercase(), exe));
        assert!(!plays("Brave", exe) && !plays("Brave", "") && !plays(r"D:\Spotify.exe", exe));
    }
    #[test]
    fn there_are_never_more_than_two() {
        let mut v = vec![];
        for id in ["a", "b", "c"] {
            toggle(&mut v, o(id));
        }
        assert_eq!(v, [o("b"), o("c")]);
        toggle(&mut v, o("b"));
        assert_eq!(v, [o("c")]);
    }
}
