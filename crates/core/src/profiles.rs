//! Bars for different things to do: one for work, one for games. The settings always hold the one in use; the others wait here.
use crate::config::{Bar, Config, Island, Look};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub bar: Bar,
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    /// Which one is in use.
    pub now: usize,
    /// The one for game mode.
    pub game: Option<usize>,
    /// Where to go back to when game mode ends.
    pub back: Option<usize>,
    /// Colours and glass belong to a profile too.
    pub look: bool,
    /// Its name next to the icon on the bar.
    pub name: bool,
    /// The wheel over the island goes to the next one.
    pub wheel: bool,
    pub list: Vec<Profile>,
}
impl Default for Profiles {
    fn default() -> Self {
        Self { now: 0, game: None, back: None, look: false, name: true, wheel: true, list: vec![] }
    }
}

/// What a bar shows and how, with everything that is the same for all of them taken from `now`.
fn dressed(theirs: &Bar, now: &Bar) -> Bar {
    let mut b = Bar {
        edge: now.edge,
        all_screens: now.all_screens,
        apps_on: now.apps_on,
        floating_panels: now.floating_panels,
        middle_click_closes: now.middle_click_closes,
        volume_in_pill: now.volume_in_pill,
        sound_pair: now.sound_pair.clone(),
        icons: now.icons.clone(),
        start_pins: now.start_pins.clone(),
        games_changed: now.games_changed.clone(),
        games_added: now.games_added.clone(),
        games_covers: now.games_covers.clone(),
        ..theirs.clone()
    };
    // Without it there would be no way back.
    if now.order.contains(&Island::Profile) && !b.order.contains(&Island::Profile) {
        let at = now.order.iter().position(|i| *i == Island::Profile).unwrap_or(0);
        b.order.insert(at.min(b.order.len()), Island::Profile);
    }
    b
}

impl Config {
    pub fn has_profiles(&self) -> bool {
        self.bar.order.contains(&Island::Profile) && !self.profiles.list.is_empty()
    }
    /// Put an island on the bar, or take it off.
    pub fn toggle_island(&mut self, i: Island) {
        if self.bar.order.contains(&i) {
            self.bar.order.retain(|x| *x != i);
            return;
        }
        self.bar.order.push(i);
        if i == Island::Profile && self.profiles.list.is_empty() {
            self.profiles.now = 0;
            self.add_profile(crate::i18n::tr("Work").into());
            self.add_profile(crate::i18n::tr("Game").into());
            // Only what matters while playing.
            self.profiles.list[1].bar.order.retain(|i| i.fixed() || matches!(i, Island::Sound | Island::Gear | Island::Profile | Island::Games));
            self.profiles.game = Some(1);
        }
    }
    /// A copy of the bar as it is now.
    pub fn add_profile(&mut self, name: String) {
        self.profiles.list.push(Profile { name, bar: self.bar.clone(), look: self.look.clone() });
    }
    pub fn remove_profile(&mut self, i: usize) {
        if i >= self.profiles.list.len() || self.profiles.list.len() < 2 {
            return;
        }
        if i == self.profiles.now {
            self.use_profile(if i == 0 { 1 } else { i - 1 });
        }
        self.profiles.list.remove(i);
        let after = |x: usize| x - usize::from(x > i);
        let now = self.profiles.now;
        self.profiles.now = after(now);
        self.profiles.game = self.profiles.game.filter(|g| *g != i).map(after);
        self.profiles.back = self.profiles.back.filter(|g| *g != i).map(after);
    }
    /// The one in use keeps what was changed since, and the other takes over.
    pub fn use_profile(&mut self, i: usize) {
        let now = self.profiles.now;
        if i == now || i >= self.profiles.list.len() {
            return;
        }
        if let Some(p) = self.profiles.list.get_mut(now) {
            (p.bar, p.look) = (self.bar.clone(), self.look.clone());
        }
        let p = &self.profiles.list[i];
        self.bar = dressed(&p.bar, &self.bar);
        if self.profiles.look {
            self.look = p.look.clone();
        }
        self.profiles.now = i;
    }
    /// The next one, or the one before, round and round.
    pub fn turn_profile(&mut self, steps: i32) {
        let n = self.profiles.list.len() as i32;
        if n > 1 {
            self.profiles.back = None;
            self.use_profile((self.profiles.now as i32 + steps).rem_euclid(n) as usize);
        }
    }
    /// Game mode begins or ends.
    pub fn game_profile(&mut self, on: bool) {
        if !on {
            if let Some(b) = self.profiles.back.take() {
                self.use_profile(b);
            }
            return;
        }
        let Some(g) = self.profiles.game.filter(|g| self.has_profiles() && *g != self.profiles.now) else { return };
        self.profiles.back = Some(self.profiles.now);
        self.use_profile(g);
    }
    pub(crate) fn repair_profiles(&mut self) {
        let p = &mut self.profiles;
        let n = p.list.len();
        p.now = p.now.min(n.saturating_sub(1));
        p.game = p.game.filter(|i| *i < n);
        p.back = p.back.filter(|i| *i < n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn two() -> Config {
        let mut c = Config::default();
        c.toggle_island(Island::Profile);
        c
    }
    #[test]
    fn the_first_two_come_with_the_island() {
        let mut c = two();
        assert_eq!((c.profiles.list.len(), c.profiles.now, c.profiles.game), (2, 0, Some(1)));
        c.toggle_island(Island::Profile);
        c.toggle_island(Island::Profile);
        assert_eq!(c.profiles.list.len(), 2);
    }
    #[test]
    fn each_keeps_its_own_bar_and_shares_the_rest() {
        let mut c = two();
        let work = c.bar.order.clone();
        c.turn_profile(1);
        assert!(!c.bar.order.contains(&Island::Cpu));
        c.bar.icon_size = 20.0;
        c.bar.icons.insert("a".into(), "b".into());
        c.look.accent = "#112233".into();
        c.turn_profile(1);
        assert_eq!((c.profiles.now, &c.bar.order, c.bar.icon_size), (0, &work, 26.0));
        assert!(c.bar.icons.contains_key("a"));
        assert_eq!(c.look.accent, "#112233");
        c.turn_profile(-1);
        assert_eq!((c.profiles.now, c.bar.icon_size), (1, 20.0));
    }
    #[test]
    fn colours_change_only_if_they_belong_to_it() {
        let mut c = two();
        c.profiles.look = true;
        c.use_profile(1);
        c.look.accent = "#112233".into();
        c.use_profile(0);
        assert_eq!(c.look.accent, "");
    }
    #[test]
    fn game_mode_goes_there_and_back() {
        let mut c = two();
        c.game_profile(true);
        assert_eq!((c.profiles.now, c.profiles.back), (1, Some(0)));
        // It survives a crash in between.
        let mut c = Config::parse(&toml::to_string_pretty(&c).unwrap());
        c.game_profile(false);
        assert_eq!((c.profiles.now, c.profiles.back), (0, None));
        // Whoever chooses another one meanwhile stays there.
        c.game_profile(true);
        c.turn_profile(1);
        c.game_profile(false);
        assert_eq!(c.profiles.now, 0);
        c.toggle_island(Island::Profile);
        c.game_profile(true);
        assert_eq!(c.profiles.now, 0);
    }
    #[test]
    fn there_is_always_a_way_back() {
        let mut c = two();
        c.profiles.list[1].bar.order.retain(|i| *i != Island::Profile);
        c.use_profile(1);
        assert!(c.bar.order.contains(&Island::Profile));
    }
    #[test]
    fn removing_one_keeps_the_others_in_place() {
        let mut c = two();
        c.add_profile("c".into());
        c.use_profile(2);
        c.remove_profile(0);
        assert_eq!((c.profiles.now, c.profiles.game, c.profiles.list.len()), (1, Some(0), 2));
        c.remove_profile(0);
        assert_eq!((c.profiles.now, c.profiles.game), (0, None));
        c.remove_profile(0);
        assert_eq!(c.profiles.list.len(), 1);
    }
}
