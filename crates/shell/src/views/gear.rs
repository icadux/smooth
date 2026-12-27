//! What is left in the headset, the keyboard, the mouse and the rest, all in one place.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Align, TextStyle};
use smooth_core::i18n::{percent, tr};
use smooth_core::rect;
use smooth_core::Rect;
use smooth_platform::gear::Kind;

const W: f32 = 320.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 34.0;
const ROW: f32 = 56.0;
const GAP: f32 = 6.0;

/// How it stands, in words.
pub fn words(p: &Powered) -> String {
    match p.battery {
        _ if !p.on => tr("Off").into(),
        Some(b) if p.charging => format!("{}, {}", percent(b), tr("charging")),
        Some(b) => percent(b),
        None if p.charging => tr("charging").into(),
        None => tr("On").into(),
    }
}
fn glyph(k: Kind) -> char {
    match k {
        Kind::Headset => g::HEADPHONES,
        Kind::Keyboard => g::KEYBOARD,
        Kind::Mouse => g::MOUSE,
        Kind::Pen => g::PEN,
        Kind::Pad => g::GAME,
        Kind::Other => g::BLUETOOTH,
    }
}
/// The ring that empties, with what it belongs to in the middle.
pub fn ring(ui: &mut Ui, r: Rect, p: &Powered, radius: f32) {
    let c = ui.c;
    let ink = match p.battery {
        _ if p.charging => c.good,
        Some(b) if b <= ui.st.cfg.gear.low => c.bad,
        _ => c.accent,
    };
    let level = p.battery.filter(|_| p.on).unwrap_or(0) as f32 / 100.0;
    ui.p.ring(r.cx(), r.cy(), radius, radius * 0.22, level, ink, c.track);
    ui.p.icon(glyph(p.kind), r, radius, if p.on { c.text } else { c.dim });
}

fn rows(st: &State) -> f32 {
    st.powered().len().max(1) as f32
}
pub fn size(st: &State) -> (f32, f32) {
    (W, PAD * 2.0 + HEAD + 8.0 + rows(st) * (ROW + GAP) - GAP)
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut h = a.cut_top(HEAD);
    a.cut_top(8.0);
    ui.icon_button(h.cut_right(HEAD), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Bar))).tip = Some(tr("Settings").into());
    ui.text(tr("Batteries"), h.inset(4.0, 0.0), 15.0, 600, c.text);
    let all = st.powered();
    if all.is_empty() {
        return ui.empty(a, g::BLUETOOTH, tr("Nothing wireless found"), "");
    }
    for p in &all {
        let r = a.cut_top(ROW);
        a.cut_top(GAP);
        ui.card(r);
        let mut q = r.inset(12.0, 0.0);
        ring(ui, q.cut_left(36.0), p, 15.0);
        q.cut_left(12.0);
        let level = p.battery.filter(|_| p.on).map_or("–".into(), percent);
        let w = ui.p.measure("100%", 17.0, 600).ceil() + 2.0;
        let n = q.cut_right(w);
        let ink = if !p.on {
            c.dim
        } else if p.battery.is_some_and(|b| b <= st.cfg.gear.low) && !p.charging {
            c.bad
        } else {
            c.text
        };
        ui.p.text(&level, rect(n.x, n.y, n.w, n.h), TextStyle { size: 17.0, weight: 600, align: Align::Right, color: ink, wrap: false });
        q.cut_right(8.0);
        let below = if !p.on {
            tr("Off")
        } else if p.charging {
            tr("Charging")
        } else {
            ""
        };
        if below.is_empty() {
            ui.text(&p.name, q, 13.5, 600, c.text);
        } else {
            ui.text(&p.name, rect(q.x, r.y + 9.0, q.w, 20.0), 13.5, 600, c.text);
            ui.text(below, rect(q.x, r.y + 28.0, q.w, 18.0), 12.0, 400, c.dim);
        }
    }
}
