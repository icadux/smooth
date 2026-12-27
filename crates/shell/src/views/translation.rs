//! Text from the screen, and what it means.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 440.0;
/// The answer, beside it.
const SIDE: f32 = 340.0;
const GAP: f32 = 22.0;
const FIELD: f32 = 40.0;
/// Room for an answer before there is one, so that the panel does not grow for a short one.
const LINES: f32 = 72.0;
const PAD: f32 = 18.0;
const HEAD: f32 = 34.0;
const FOOT: f32 = 36.0;
/// How large the letters are, before and after.
const BEFORE: f32 = 12.5;
const AFTER: f32 = 16.0;
const LABEL: f32 = 22.0;

fn before(st: &State) -> &str {
    if st.cfg.translate.original {
        &st.translation.text
    } else {
        ""
    }
}
fn after(st: &State) -> &str {
    match st.translation.stage {
        Translating::Done | Translating::Failed => &st.translation.result,
        Translating::Asking => tr("Translating…"),
        _ => tr("Reading…"),
    }
}
/// How high all of the text is.
fn height(st: &State, sh: &Shared, w: f32) -> f32 {
    let tall = |s: &str, size| if s.is_empty() { 0.0 } else { sh.measure(s, size, 400, Some(w)).1.ceil() + 2.0 };
    let b = tall(before(st), BEFORE);
    b + if b > 0.0 { LABEL + 14.0 } else { 0.0 } + LABEL + tall(after(st), AFTER)
}
/// What the side says below the field.
fn reply(st: &State) -> &str {
    let r = &st.translation.reply;
    match r.stage {
        Translating::Asking => tr("Translating…"),
        Translating::Rest | Translating::Reading => "",
        _ => &r.result,
    }
}
fn side(st: &State, sh: &Shared) -> f32 {
    let text = reply(st);
    let h = if text.is_empty() { 0.0 } else { sh.measure(text, AFTER, 400, Some(SIDE)).1.ceil() + 2.0 };
    LABEL + FIELD + 14.0 + LABEL + h.max(LINES)
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let room = (ctx.h * 0.6).max(200.0);
    let (mut w, mut h) = (W, height(st, sh, W - PAD * 2.0));
    if st.cfg.translate.reply {
        w += GAP * 2.0 + SIDE;
        h = h.max(side(st, sh));
    }
    (w, PAD * 2.0 + HEAD + 8.0 + h.min(room) + 12.0 + FOOT)
}
fn answer(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let r = &st.translation.reply;
    let mut head = a.cut_top(HEAD);
    a.cut_top(8.0);
    // Close and settings stand above it as well.
    head.cut_right(HEAD * 2.0 + 8.0);
    ui.text(tr("Answer"), head, 15.0, 600, c.text);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(12.0);
    ui.text(st.cfg.translate.target().name(), a.cut_top(LABEL), 11.5, 600, c.faint);
    ui.field(a.cut_top(FIELD), Field::Reply, tr("Write your answer"), None, 14.0);
    a.cut_top(14.0);
    ui.text(if r.name.is_empty() { tr("Their language") } else { &r.name }, a.cut_top(LABEL), 11.5, 600, c.accent);
    let ink = match r.stage {
        Translating::Done if st.reply_ready() => c.text,
        Translating::Failed => c.warn,
        _ => c.dim,
    };
    ui.p.clip(a);
    ui.para(reply(st), a, AFTER, ink);
    ui.p.unclip();
    if r.name.is_empty() {
        return;
    }
    let w = ui.p.measure(&r.name, 13.0, 600) + 32.0;
    ui.button(foot.cut_right(w), None, &r.name, Kind::Normal, Act::Open(What::Menu(Menu::ReplyTo))).detail = tr("Answer in").into();
    foot.cut_right(8.0);
    if st.reply_ready() {
        let w = ui.p.measure(tr("Paste"), 13.0, 600) + 58.0;
        let s = ui.button(foot.cut_left(w), Some(g::PASTE), tr("Paste"), Kind::Primary, Act::Scene(Scene::PasteReply));
        s.detail = r.result.clone();
        s.tip = Some(tr("Puts it where you were typing, without sending it").into());
        foot.cut_left(8.0);
        let w = ui.p.measure(tr("Copy"), 13.0, 600) + 58.0;
        ui.button(foot.cut_left(w), Some(g::COPY), tr("Copy"), Kind::Normal, Act::Copy(r.result.clone())).detail = tr("Answer").into();
    } else if !st.draft(Field::Reply).trim().is_empty() && r.stage != Translating::Asking {
        let w = ui.p.measure(tr("Translate"), 13.0, 600) + 58.0;
        ui.button(foot.cut_left(w), Some(g::TRANSLATE), tr("Translate"), Kind::Primary, Act::Submit(Field::Reply)).detail = tr("Answer").into();
    }
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    if st.cfg.translate.reply {
        let s = a.cut_right(SIDE);
        let line = a.cut_right(GAP * 2.0);
        ui.p.fill(rect(line.cx() - 0.5, line.y + 4.0, 1.0, line.h - 8.0), 0.0, c.track);
        answer(ui, s);
        let mut top = rect(s.x, s.y, s.w, HEAD);
        ui.icon_button(top.cut_right(HEAD), g::CLOSE, tr("Close"), Act::Close);
        top.cut_right(4.0);
        ui.icon_button(top.cut_right(HEAD), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Translate)));
    }
    let mut head = a.cut_top(HEAD);
    a.cut_top(8.0);
    if !st.cfg.translate.reply {
        ui.icon_button(head.cut_right(HEAD), g::CLOSE, tr("Close"), Act::Close);
        head.cut_right(4.0);
        ui.icon_button(head.cut_right(HEAD), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Translate)));
    }
    ui.text(tr("Translation"), head, 15.0, 600, c.text);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(12.0);
    let label = st.cfg.translate.target().name();
    let w = ui.p.measure(label, 13.0, 600) + 32.0;
    ui.button(foot.cut_right(w), None, label, Kind::Normal, Act::Open(What::Menu(Menu::TranslateTo))).detail = tr("Translate to").into();
    foot.cut_right(8.0);
    if st.translation.stage == Translating::Done {
        let w = ui.p.measure(tr("Copy"), 13.0, 600) + 58.0;
        ui.button(foot.cut_left(w), Some(g::COPY), tr("Copy"), Kind::Primary, Act::Copy(st.translation.result.clone())).detail = after(st).into();
        foot.cut_left(8.0);
    }
    let w = ui.p.measure(tr("Another area"), 13.0, 600) + 58.0;
    ui.button(foot.cut_left(w), Some(g::TRANSLATE), tr("Another area"), Kind::Normal, Act::Scene(Scene::Translate { ask: true })).detail =
        if st.translation.stage == Translating::Done { String::new() } else { after(st).into() };
    let h = height(st, ui.p.shared(), a.w);
    ui.out.body = Some((a, h));
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a: Rect = ui.p.area();
    let b = before(st);
    if !b.is_empty() {
        ui.text(tr("On the screen"), a.cut_top(LABEL), 11.5, 600, c.faint);
        let h = ui.para(b, a, BEFORE, c.dim);
        a.cut_top(h.ceil() + 16.0);
    }
    ui.text(st.cfg.translate.target().name(), a.cut_top(LABEL), 11.5, 600, c.accent);
    let ink = match st.translation.stage {
        Translating::Done => c.text,
        Translating::Failed => c.warn,
        _ => c.dim,
    };
    ui.para(after(st), a, AFTER, ink);
}
