//! Game mode: what steps back while somebody plays, and comes back afterwards.
use crate::app::{App, Tick};
use crate::ui::g;
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_platform::{audio, game, util, wins};
use std::sync::{Arc, Mutex};

/// What was changed for the game. Threads fill it in, so that the bar never waits.
#[derive(Default)]
struct Changed {
    waiting: Option<game::Waiting>,
    wallpaper: Option<String>,
    over: bool,
}
#[derive(Default)]
pub struct Mode {
    changed: Arc<Mutex<Changed>>,
    /// The game that is played, once there is one.
    pid: Option<u32>,
    /// It was turned off by hand while this one ran, so it does not come back by itself.
    refused: Option<u32>,
    music: bool,
}

/// Which programs wait for the game.
fn note() -> std::path::PathBuf {
    crate::app::file("waiting.json")
}
/// A copy that crashed during a game may have left programs waiting.
pub fn recover() {
    game::Waiting::recover(&note());
}

impl App {
    pub fn game_mode(&mut self, on: bool, aloud: bool) {
        if self.st.game_mode == on {
            return;
        }
        self.st.game_mode = on;
        self.set(|c| c.game_profile(on));
        self.dirty |= topic::VIEW;
        if on {
            self.mode.changed = Default::default();
            if self.st.cfg.games.wallpaper {
                let c = self.mode.changed.clone();
                util::thread("wallpaper", move || {
                    let exe = game::rest_wallpaper();
                    let mut c = lock(&c);
                    match exe {
                        Some(e) if c.over => game::wake_wallpaper(&e),
                        e => c.wallpaper = e,
                    }
                });
            }
            self.game_music();
        } else {
            self.mode.refused = self.mode.pid.take();
            if std::mem::take(&mut self.mode.music) {
                let _ = self.to.audio.send(audio::Cmd::Music(None));
            }
            let c = self.mode.changed.clone();
            // Here and now: the program may be about to end.
            undo(&c);
        }
        if aloud {
            self.brief(g::GAME, if on { tr("Game mode is on") } else { tr("Game mode is off") }.into(), None);
        }
        self.after(Tick::Look, 50);
    }
    /// One of its settings was changed: start again with the new ones.
    pub fn game_again(&mut self) {
        if self.st.game_mode {
            self.game_mode(false, false);
            self.mode.refused = None;
            self.game_mode(true, false);
        }
    }
    pub fn game_music_again(&mut self) {
        self.mode.music = false;
        self.game_music();
    }
    /// The music may start after the game.
    pub fn game_music(&mut self) {
        let Some(t) = self.st.track.as_ref().filter(|_| self.st.game_mode && self.st.cfg.games.music && !self.mode.music) else { return };
        let _ = self.to.audio.send(audio::Cmd::Music(Some((t.app.clone(), self.st.cfg.games.music_volume))));
        self.mode.music = true;
    }
    /// Called whenever another window is in front. `known`: it is certainly a game.
    pub fn game_look(&mut self, front: isize, known: bool) {
        let running = |a: &App, pid: u32| a.st.wins.iter().any(|w| w.pid == pid);
        let pid = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.pid);
        if self.mode.refused.is_some_and(|p| !running(self, p) && !game::alive(p)) {
            self.mode.refused = None;
        }
        if !self.st.game_mode && known && self.st.cfg.games.auto && pid.is_some() && self.mode.refused != pid {
            self.game_mode(true, true);
        }
        if !self.st.game_mode {
            return;
        }
        if let Some(p) = self.mode.pid.filter(|p| !running(self, *p)) {
            if !game::alive(p) {
                self.game_mode(false, true);
                return;
            }
            // Between two windows, or on its way out.
            self.after(Tick::Look, 3000);
        }
        // Turned on by hand, whatever fills the screen is the game.
        if let Some(p) = pid.filter(|p| (known || self.mode.pid.is_none() && wins::fullscreen(front).is_some()) && self.mode.pid != Some(*p)) {
            self.mode.pid = Some(p);
            if self.st.cfg.games.priority {
                let (c, keep) = (self.mode.changed.clone(), self.st.cfg.games.keep.clone());
                util::thread("priority", move || {
                    let mut c = lock(&c);
                    if let Some(w) = c.waiting.take() {
                        w.end();
                    }
                    if !c.over {
                        c.waiting = Some(game::Waiting::start(p, &util::process_path(p).unwrap_or_default(), &keep, &note()));
                    }
                });
            }
        }
    }
}
fn lock(c: &Mutex<Changed>) -> std::sync::MutexGuard<'_, Changed> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}
fn undo(c: &Mutex<Changed>) {
    let mut c = lock(c);
    c.over = true;
    if let Some(w) = c.waiting.take() {
        w.end();
    }
    if let Some(e) = c.wallpaper.take() {
        game::wake_wallpaper(&e);
    }
}
