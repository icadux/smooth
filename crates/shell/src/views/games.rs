//! The folder of games, and the panel with every icon in the background.
use super::quick::{tray, tray_icon};
use crate::icons::{COVER as COVER_KEY, HERO as HERO_KEY, POSTER};
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{rgb, Color};
use smooth_core::date::Date;
use smooth_core::i18n::{day_month, span, tr};
use smooth_core::shelf::Game;
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const COLS: usize = 4;
const WIDE: f32 = 128.0;
/// A cover, two by three, and the name below it.
const COVER: (f32, f32) = (112.0, 168.0);
const TILE: f32 = COVER.1 + 36.0;
/// More rows than these are scrolled.
const ROWS: f32 = 1.6;
const HERO: f32 = 172.0;
const MODE: f32 = 62.0;
const HEAD: f32 = 34.0;
/// The list: what stands above it, a line of it, and how many of them fit.
const TOP: f32 = 62.0;
const LINE: f32 = 60.0;
const LINES: f32 = 7.5;
const PIC: f32 = 48.0;
const CELL: f32 = 44.0;

/// Every game but the one on top.
fn rows(st: &State) -> usize {
    st.games_shown().len().saturating_sub(1).div_ceil(COLS)
}
fn lines(st: &State) -> usize {
    st.games_shown().len().div_ceil(2)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if !st.cfg.bar.games_big {
        let n = lines(st) as f32;
        let list = if n > 0.0 { n.min(LINES) * LINE } else { 150.0 };
        return (PAD * 2.0 + COLS as f32 * WIDE, (PAD * 2.0 + TOP + list + 12.0 + MODE).min(ctx.h - 90.0));
    }
    let list = rows(st) as f32;
    let list = if list > 0.0 { 12.0 + if list > 1.0 { ROWS } else { 1.0 } * TILE } else { 0.0 };
    (PAD * 2.0 + COLS as f32 * WIDE, (PAD * 2.0 + HEAD + 6.0 + HERO + list + 12.0 + MODE).min(ctx.h - 90.0))
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, glyph: char, label: &str, act: Act) {
    let mut h = a.cut_top(HEAD);
    a.cut_top(6.0);
    ui.icon_button(h.cut_right(HEAD), glyph, label, act).tip = Some(label.into());
    ui.text(title, h.inset(4.0, 0.0), 15.0, 600, ui.c.text);
}
/// Threads of light that cross each other, thin at both ends.
fn wave(ui: &Ui, r: Rect) {
    const THREADS: usize = 9;
    let (from, to) = if ui.c.dark { (rgb(0x3fe0d0), rgb(0xa06bff)) } else { (rgb(0x0f9d94), rgb(0x7a3ff0)) };
    for i in 0..THREADS {
        let k = i as f32 / (THREADS - 1) as f32;
        let v: Vec<f32> = (0..=48)
            .map(|n| {
                let x = n as f32 / 48.0;
                let swell = (x * std::f32::consts::PI).sin().max(0.0).powf(1.6);
                0.5 + 0.48 * (k * 2.0 - 1.0) * swell * (x * std::f32::consts::TAU * 1.25 + k * 0.9 + 0.4).sin()
            })
            .collect();
        ui.p.chart(r, &v, 1.1, from.mix(to, k).alpha(0.75), false);
    }
}
/// The games as a list, the one played last first.
fn list(ui: &mut Ui) {
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(TOP);
    super::quick::mode_tile(ui, a.cut_bottom(MODE));
    a.cut_bottom(12.0);
    let n = ui.st.games_shown().len();
    let label = tr("Customize");
    let w = ui.p.measure(label, 13.0, 600).ceil() + 32.0;
    let b = top.cut_right(w);
    ui.button(rect(b.x, b.y + 6.0, b.w, 36.0), None, label, Kind::Normal, Act::Open(What::Quick(Quick::Games)));
    top.cut_left(8.0);
    let title = tr("Ready to play?");
    let sub = if n == 1 { tr("1 game in the library").to_string() } else { tr("{} games in the library").replace("{}", &n.to_string()) };
    ui.text(title, rect(top.x, top.y, top.w - 12.0, 28.0), 20.0, 700, ui.c.text);
    ui.text(&sub, rect(top.x, top.y + 28.0, top.w - 12.0, 18.0), 12.0, 400, ui.c.dim);
    let used = ui.p.measure(title, 20.0, 700).max(ui.p.measure(&sub, 12.0, 400)) + 18.0;
    let free = rect(top.x + used, top.y + 6.0, top.w - used - 14.0, 36.0);
    if free.w > 90.0 {
        wave(ui, free);
    }
    if n == 0 {
        return ui.empty(a, g::GAME, tr("No games here"), tr("The button above adds one"));
    }
    ui.out.body = Some((a, lines(ui.st) as f32 * LINE));
}
fn line(ui: &mut Ui, r: Rect, game: &Game) {
    let st = ui.st;
    let open = st.game_window(game);
    let time = played(st, game);
    let s = ui.spot(r.inset(2.0, 2.0), &game.name, 14.0, open.map_or(Act::Launch(game.id.clone()), Act::Window));
    s.alt = Act::Open(What::Menu(Menu::Game(game.id.clone())));
    s.detail = time.clone();
    s.tip = Some(if time.is_empty() { game.name.clone() } else { format!("{} · {time}", game.name) });
    let mut a = r.inset(8.0, 6.0);
    let q = a.cut_left(PIC);
    art(ui, game, q, 11.0, false);
    if open.is_some() {
        ui.p.circle(q.right() - 3.0, q.bottom() - 3.0, 5.0, ui.c.good);
    }
    a.cut_left(12.0);
    match smooth_core::shelf::series(&game.name) {
        Some((series, title)) => {
            ui.text(series, rect(a.x, a.y + 5.0, a.w, 16.0), 11.0, 400, ui.c.dim);
            ui.text(title, rect(a.x, a.y + 21.0, a.w, 20.0), 13.5, 600, ui.c.text);
        }
        None => ui.text(&game.name, a, 13.5, 600, ui.c.text),
    }
}
pub fn draw(ui: &mut Ui) {
    if !ui.st.cfg.bar.games_big {
        return list(ui);
    }
    let mut a = ui.p.area().inset(PAD, PAD);
    head(ui, &mut a, tr("Games"), g::SETTINGS, tr("Choose the games"), Act::Open(What::Quick(Quick::Games)));
    super::quick::mode_tile(ui, a.cut_bottom(MODE));
    a.cut_bottom(12.0);
    let list = ui.st.games_shown();
    let Some(first) = list.first() else { return ui.empty(a, g::GAME, tr("No games here"), tr("The button above adds one")) };
    hero(ui, a.cut_top(HERO), first);
    if list.len() > 1 {
        a.cut_top(12.0);
        ui.out.body = Some((a, rows(ui.st) as f32 * TILE));
    }
}
pub fn body(ui: &mut Ui) {
    let mut a = ui.p.area();
    let list = ui.st.games_shown();
    if !ui.st.cfg.bar.games_big {
        for row in list.chunks(2) {
            for (g, r) in row.iter().zip(a.cut_top(LINE).columns(2, 0.0)) {
                line(ui, r, g);
            }
        }
        return;
    }
    for row in list.get(1..).unwrap_or_default().chunks(COLS) {
        for (g, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, g);
        }
    }
}

/// How much it was played, or when.
fn played(st: &State, game: &Game) -> String {
    let t = game.time(&st.screen, st.today());
    if t.today >= 60 {
        tr("{} today").replace("{}", &span(t.today))
    } else if t.week >= 60 {
        tr("{} this week").replace("{}", &span(t.week))
    } else if t.last > 0 {
        tr("Last played on {}").replace("{}", &day_month(Date::of(t.last)))
    } else {
        String::new()
    }
}
/// Fills `r` with the picture of a game. Without one its icon stands before its own colours.
fn art(ui: &mut Ui, game: &Game, r: Rect, round: f32, lies: bool) {
    let st = ui.st;
    let own = st.cfg.bar.games_covers.get(&game.id).map(|p| format!("{}{p}", if lies { HERO_KEY } else { COVER_KEY }));
    let shop = if lies { (&game.hero, HERO_KEY) } else { (&game.cover, COVER_KEY) };
    let key = own.or_else(|| (!shop.0.is_empty()).then(|| format!("{}{}", shop.1, shop.0)));
    ui.p.fill(r, round, ui.c.card);
    if !ui.p.sees(r) {
        return;
    }
    if let Some(b) = key.as_ref().and_then(|k| st.icon(k)) {
        // In a square there is only room for the upper part, where faces are.
        return ui.p.image_from(&b, r, round, 1.0, if r.w == r.h { 0.22 } else { 0.5 });
    }
    if let Some(b) = st.icon(&format!("{POSTER}{}", game.icon)) {
        ui.p.image(&b, r, round, 1.0);
    }
    let at = if lies { rect(r.right() - 132.0, r.y, 104.0, r.h).center(104.0, 104.0) } else { r.center((r.w * 0.68).min(64.0), (r.w * 0.68).min(64.0)) };
    picture(ui, game, at);
}

/// The game played last, ready to go on.
fn hero(ui: &mut Ui, r: Rect, game: &Game) {
    let st = ui.st;
    const ROUND: f32 = 18.0;
    art(ui, game, r, ROUND, true);
    let black = Color::BLACK;
    ui.p.fill_gradient(r, ROUND, &[(0.2, black.alpha(0.0)), (1.0, black.alpha(0.82))], false);
    let open = st.game_window(game);
    let act = open.map_or(Act::Launch(game.id.clone()), Act::Window);
    let label = if open.is_some() { tr("Back to the game") } else { tr("Play the game") };
    let s = ui.spot(r, &format!("{}: {label}", game.name), ROUND, act);
    s.alt = Act::Open(What::Menu(Menu::Game(game.id.clone())));
    let mut a = r.inset(18.0, 14.0);
    let mut line = a.cut_bottom(44.0);
    let w = ui.p.measure(label, 13.0, 600).ceil() + 58.0;
    let b = line.cut_right(w).center(w, 36.0);
    line.cut_right(12.0);
    // Only a picture of a button: the whole card is one.
    ui.p.fill(b, 14.0, ui.c.accent);
    let mut q = b.inset(15.0, 0.0);
    ui.p.icon(g::PLAY, q.cut_left(14.0), 12.0, ui.c.on_accent);
    q.cut_left(7.0);
    ui.text(label, q, 13.0, 600, ui.c.on_accent);
    let white = rgb(0xffffff);
    let sub = if open.is_some() { [tr("Open now").to_string(), played(st, game)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ") } else { played(st, game) };
    let up = if sub.is_empty() { 9.0 } else { 0.0 };
    ui.text(&game.name, rect(line.x, line.y + up, line.w, 26.0), 19.0, 600, white);
    ui.text(&sub, rect(line.x, line.y + 26.0, line.w, 18.0), 12.0, 400, white.alpha(0.78));
}

fn tile(ui: &mut Ui, r: Rect, game: &Game) {
    let st = ui.st;
    let q = rect(r.cx() - COVER.0 / 2.0, r.y + 3.0, COVER.0, COVER.1);
    art(ui, game, q, 14.0, false);
    let open = st.game_window(game);
    let time = played(st, game);
    let s = ui.spot(q, &game.name, 14.0, open.map_or(Act::Launch(game.id.clone()), Act::Window));
    s.alt = Act::Open(What::Menu(Menu::Game(game.id.clone())));
    s.detail = time.clone();
    s.tip = Some(if time.is_empty() { game.name.clone() } else { format!("{} · {time}", game.name) });
    if open.is_some() {
        ui.p.circle(q.right() - 13.0, q.y + 13.0, 5.0, ui.c.good);
    }
    ui.center(&game.name, rect(r.x + 4.0, q.bottom() + 6.0, r.w - 8.0, 18.0), 12.0, 500, ui.c.text);
}
pub(super) fn picture(ui: &mut Ui, game: &Game, r: Rect) {
    ui.picture(&IconRef::App(game.icon.clone()), r);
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
