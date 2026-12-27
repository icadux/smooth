//! What makes a sound right now, shown when the pointer rests on the pill.
use super::bar::percent;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};

const W: f32 = 400.0;
const PAD: f32 = 14.0;
const LINE: f32 = 34.0;
const OTHER: f32 = 92.0;
/// More than these at once is noise in every sense.
const MOST: usize = 3;

/// The players next to the current one.
fn others(st: &State) -> impl Iterator<Item = &Player> {
    let now = st.track.as_ref().map_or("", |t| t.app.as_str());
    st.players.iter().filter(move |p| !p.app.eq_ignore_ascii_case(now) && (p.playing || p.can_play_pause)).take(MOST)
}
pub fn size(st: &State) -> (f32, f32) {
    (W, PAD * 2.0 + 116.0 + 8.0 + LINE + others(st).count() as f32 * (OTHER + 8.0))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    let Some(t) = &st.track else { return ui.empty(a, g::MUSIC, tr("Nothing is playing"), "") };
    super::home::media(ui, a.cut_top(116.0));
    a.cut_top(8.0);
    let mut line = a.cut_top(LINE);
    if t.can_seek {
        for (by, label) in [(10.0, tr("10 seconds on")), (-10.0, tr("10 seconds back"))] {
            let r = line.cut_right(44.0);
            line.cut_right(6.0);
            ui.p.fill(r, 12.0, ui.c.card);
            ui.center(if by > 0.0 { "+10" } else { "−10" }, r, 12.0, 600, ui.c.text);
            ui.spot(r, label, 12.0, Act::Skip(by)).tip = Some(label.into());
        }
    }
    volume(ui, line, &t.app);
    let list: Vec<Player> = others(st).cloned().collect();
    for p in &list {
        a.cut_top(8.0);
        other(ui, a.cut_top(OTHER), p);
    }
}

/// The volume of one player only.
pub fn volume(ui: &mut Ui, mut r: Rect, app: &str) {
    let st = ui.st;
    let Some(s) = st.session_of(app) else {
        return ui.text(tr("Its volume cannot be changed here"), r.inset(6.0, 0.0), 12.0, 400, ui.c.faint);
    };
    let v = if s.muted { 0.0 } else { s.volume };
    ui.right(&percent(v), r.cut_right(44.0), 12.5, 600, ui.c.text);
    let b = r.cut_left(34.0);
    let label = if s.muted { tr("Unmute") } else { tr("Mute") };
    ui.icon_button(b.center(32.0, 32.0), if s.muted { g::MUTE } else { g::SPEAKER }, label, Act::MuteApp(s.exe.clone(), !s.muted));
    r.cut_left(6.0);
    ui.slider(r.center(r.w, 26.0), v, None, tr("Volume"), Slide::App(s.exe.clone()));
}

fn other(ui: &mut Ui, r: Rect, p: &Player) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 18.0, c.card);
    let mut a = r.inset(12.0, 8.0);
    let mut top = a.cut_top(40.0);
    let i = top.cut_left(34.0).center(32.0, 32.0);
    let app = st.session_of(&p.app).map_or(p.app.clone(), |s| s.exe.clone());
    ui.picture(&IconRef::App(app.clone()), i);
    if let Some(act) = super::home::player_target(st, &p.app) {
        ui.spot(i, tr("Open"), 9.0, act);
    }
    top.cut_left(12.0);
    let cmd = |b| Act::Media(Cmd::Preview(p.key, b));
    if p.can_next {
        ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::NEXT, tr("Next"), cmd(Button::Next));
    }
    if p.can_play_pause {
        let (glyph, label, b) = if p.playing { (g::PAUSE, tr("Pause"), Button::Pause) } else { (g::PLAY, tr("Play"), Button::Play) };
        ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), glyph, label, cmd(b));
    }
    if p.can_prev {
        ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::PREV, tr("Previous"), cmd(Button::Previous));
    }
    top.cut_right(8.0);
    let name = st.app_name(&app);
    let title = if p.title.is_empty() { &name } else { &p.title };
    ui.text(title, rect(top.x, top.y + 1.0, top.w, 19.0), 13.0, 600, c.text);
    ui.text(if p.artist.is_empty() { &name } else { &p.artist }, rect(top.x, top.y + 20.0, top.w, 17.0), 11.5, 400, c.dim);
    volume(ui, a, &p.app);
}
