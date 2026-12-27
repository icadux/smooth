//! The folder of games, and the panel with every icon in the background.
use super::quick::{tray, tray_icon};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::shelf::Game;
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const COLS: usize = 4;
const TILE: f32 = 96.0;
/// Wide enough for names of three words.
const WIDE: f32 = 116.0;
/// More rows than these are scrolled.
const ROWS: f32 = 4.4;
const HEAD: f32 = 34.0;
const CELL: f32 = 44.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = st.games_shown().len().div_ceil(COLS).max(1) as f32;
    (PAD * 2.0 + COLS as f32 * WIDE, (PAD * 2.0 + HEAD + 6.0 + rows.min(ROWS) * TILE).min(ctx.h - 90.0))
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, glyph: char, label: &str, act: Act) {
    let mut h = a.cut_top(HEAD);
    a.cut_top(6.0);
    ui.icon_button(h.cut_right(HEAD), glyph, label, act).tip = Some(label.into());
    ui.text(title, h.inset(4.0, 0.0), 15.0, 600, ui.c.text);
}
pub fn draw(ui: &mut Ui) {
    let mut a = ui.p.area().inset(PAD, PAD);
    head(ui, &mut a, tr("Games"), g::SETTINGS, tr("Choose the games"), Act::Open(What::Quick(Quick::Games)));
    let n = ui.st.games_shown().len();
    if n == 0 {
        ui.empty(a, g::GAME, tr("No games here"), tr("The button above adds one"));
    } else {
        ui.out.body = Some((a, n.div_ceil(COLS) as f32 * TILE));
    }
}
pub fn body(ui: &mut Ui) {
    let mut a = ui.p.area();
    let list = ui.st.games_shown();
    for row in list.chunks(COLS) {
        for (g, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, g);
        }
    }
}
fn tile(ui: &mut Ui, r: Rect, game: &Game) {
    let q = r.inset(3.0, 3.0);
    let s = ui.spot(q, &game.name, 16.0, Act::Launch(game.id.clone()));
    s.alt = Act::Open(What::Menu(Menu::Game(game.id.clone())));
    s.tip = Some(game.name.clone());
    picture(ui, game, rect(q.cx() - 22.0, q.y + 11.0, 44.0, 44.0));
    ui.center(&game.name, rect(q.x + 4.0, q.bottom() - 27.0, q.w - 8.0, 18.0), 11.5, 400, ui.c.text);
}
pub(super) fn picture(ui: &mut Ui, game: &Game, r: Rect) {
    let key = ui.st.cfg.bar.icons.get(&game.id).unwrap_or(&game.icon).clone();
    ui.picture(&IconRef::App(key), r);
}

fn columns(n: usize) -> usize {
    n.clamp(5, 6)
}
pub fn tray_size(st: &State) -> (f32, f32) {
    let n = tray(st).len();
    let cols = columns(n);
    (PAD * 2.0 + cols as f32 * CELL, PAD * 2.0 + HEAD + 6.0 + n.div_ceil(cols).max(1) as f32 * CELL)
}
pub fn draw_tray(ui: &mut Ui) {
    let mut a = ui.p.area().inset(PAD, PAD);
    head(ui, &mut a, tr("In the background"), g::PIN, tr("Pin icons"), Act::Open(What::Quick(Quick::Tray)));
    let icons = tray(ui.st);
    if icons.is_empty() {
        return ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
    }
    let cols = columns(icons.len());
    for row in icons.chunks(cols) {
        for (i, r) in row.iter().zip(a.cut_top(CELL).columns(cols, 0.0)) {
            tray_icon(ui, *i, r.center(40.0, 40.0));
        }
    }
}
