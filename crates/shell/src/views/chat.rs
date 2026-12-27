//! Talking with Claude: the conversations on the left, the open one on the right.
use crate::state::*;
use crate::ui::*;
use smooth_core::chat::{group, listed, listed_code, plain, Chat, Code, Message};
use smooth_core::date::{Date, DAY};
use smooth_core::i18n::day_month;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
/// The list of conversations.
pub const LIST: f32 = 248.0;
const TALK: f32 = 516.0;
const ROW: f32 = 38.0;
const SIZE: f32 = 13.5;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let w = TALK + if st.cfg.home.chat_list { LIST } else { 0.0 };
    (w.min(ctx.w - 24.0), 620.0_f32.min(ctx.h - 90.0))
}
fn current(st: &State) -> Option<&Chat> {
    st.talk.chats.iter().find(|c| Some(c.id) == st.talk.open)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.cfg.home.chat_list {
        let l = a.cut_left(LIST);
        ui.p.fill(rect(l.right(), 16.0, 1.0, l.h - 32.0), 0.0, c.line);
        list(ui, l.inset(12.0, PAD));
    }
    let mut a = a.inset(PAD, PAD);
    let mut head = a.cut_top(34.0);
    a.cut_top(10.0);
    ui.icon_button(head.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Home));
    let shown = st.cfg.home.chat_list;
    let s = ui.icon_button(head.cut_left(34.0).center(32.0, 32.0), g::LIST, if shown { tr("Hide the conversations") } else { tr("Show the conversations") }, Act::Talk(Talk::List));
    s.role = Role::Toggle(shown);
    s.tip = Some(s.label.clone());
    head.cut_left(8.0);
    let s = ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::ADD, tr("New conversation"), Act::Talk(Talk::New));
    s.tip = Some(s.label.clone());
    let chat = current(st);
    ui.text(chat.map_or(tr("New conversation"), |c| &c.title), head, 14.5, 600, c.text);

    let mut foot = a.cut_bottom(44.0);
    a.cut_bottom(10.0);
    let b = foot.cut_right(44.0);
    foot.cut_right(8.0);
    ui.field(foot, Field::Chat, if chat.is_some() { tr("Go on…") } else { tr("What do you need?") }, None, SIZE);
    if st.talk.busy.is_some() {
        ui.p.fill(b, 14.0, c.track);
        ui.p.fill(b.center(12.0, 12.0), 3.0, c.text);
        ui.spot(b, tr("Stop"), 14.0, Act::Talk(Talk::Stop)).tip = Some(tr("Stop").into());
    } else {
        let some = !st.draft(Field::Chat).trim().is_empty();
        ui.p.fill(b, 14.0, if some { c.accent } else { c.track });
        ui.p.icon(g::SEND, b, 16.0, if some { c.on_accent } else { c.faint });
        ui.spot(b, tr("Send"), 14.0, Act::Submit(Field::Chat));
    }
    match chat {
        Some(chat) => {
            let mut y = 0.0;
            for i in 0..chat.messages.len() {
                y += message_height(ui, chat, i, a.w);
            }
            ui.out.body = Some((a, y));
        }
        None => ui.empty(a, g::CHAT, &super::bar::greeting(st), tr("Ask anything. It uses your Claude plan.")),
    }
}

fn list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.button(a.cut_top(36.0), Some(g::ADD), tr("New conversation"), Kind::Normal, Act::Talk(Talk::New));
    a.cut_top(8.0);
    ui.field(a.cut_top(34.0), Field::ChatFilter, tr("Search"), Some(g::SEARCH), 12.5);
    a.cut_top(8.0);
    // The others are with the account, where only the site can show them.
    ui.button(a.cut_bottom(34.0), Some(g::GLOBE), tr("Open claude.ai"), Kind::Normal, Act::Url("https://claude.ai".into()));
    a.cut_bottom(8.0);
    let q = st.draft(Field::ChatFilter);
    let (found, code) = (listed(&st.talk.chats, q), listed_code(&st.talk.code, q));
    if found.is_empty() && code.is_empty() {
        let text = if st.talk.chats.is_empty() && st.talk.code.is_empty() { tr("Your conversations appear here") } else { tr("Nothing found") };
        return ui.center(text, a.cut_top(60.0), 12.0, 400, c.faint);
    }
    let names = [tr("Today"), tr("Yesterday"), tr("Last 7 days"), tr("Earlier")];
    let mut last = None;
    let gone = st.talk.first.saturating_sub(found.len());
    for chat in found.into_iter().skip(st.talk.first) {
        let g = group(chat.at, st.today());
        if last != Some(g) {
            if a.h < 26.0 + ROW {
                break;
            }
            last = Some(g);
            ui.text(names[g], a.cut_top(26.0).inset(10.0, 0.0), 11.5, 600, c.dim);
        }
        if a.h < ROW {
            break;
        }
        row(ui, chat, a.cut_top(ROW).inset(0.0, 1.0));
    }
    if code.is_empty() || a.h < 26.0 + ROW {
        return;
    }
    ui.text(tr("From Claude Code"), a.cut_top(26.0).inset(10.0, 0.0), 11.5, 600, c.dim);
    for one in code.into_iter().skip(gone) {
        if a.h < ROW {
            break;
        }
        code_row(ui, one, a.cut_top(ROW).inset(0.0, 1.0));
    }
}
/// One of Claude Code. It goes on over there, where it has its tools and files.
fn code_row(ui: &mut Ui, one: &Code, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let when = if group(one.at, st.today()) == 0 { st.clock(one.at.rem_euclid(DAY) / 60) } else { day_month(Date::of(one.at)) };
    let s = ui.spot(r, &format!("{}, {when}", one.title), 11.0, Act::GoOn(one.session.clone(), one.folder.clone()));
    s.tip = Some(one.title.clone());
    let mut q = r.inset(10.0, 0.0);
    let w = ui.p.measure(&when, 11.0, 400).ceil() + 1.0;
    ui.text(&when, q.cut_right(w), 11.0, 400, c.faint);
    q.cut_right(8.0);
    ui.text(&one.title, q, 12.5, 400, c.text);
}
fn row(ui: &mut Ui, chat: &Chat, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.talk.rename == Some(chat.id) {
        return ui.field(r, Field::ChatName, tr("Name"), None, 12.5);
    }
    let on = st.talk.open == Some(chat.id);
    if on {
        ui.p.fill(r, 11.0, c.raised);
    }
    let s = ui.spot(r, &chat.title, 11.0, Act::Talk(Talk::Open(chat.id)));
    s.role = Role::Radio(on);
    s.alt = Act::Open(What::Menu(Menu::Chat(chat.id)));
    let mut q = r.inset(10.0, 0.0);
    let more = q.cut_right(24.0);
    if st.talk.busy == Some(chat.id) {
        ui.p.circle(more.x - 4.0, more.cy(), 3.0, c.accent);
        q.cut_right(10.0);
    }
    ui.text(&chat.title, q, 12.5, if on { 600 } else { 400 }, c.text);
    ui.icon_button(more.center(26.0, 26.0), g::MORE, &format!("{}: {}", chat.title, tr("more")), Act::Open(What::Menu(Menu::Chat(chat.id))));
}

/// The part of a message that is text, as it is shown.
fn words(m: &Message) -> String {
    if m.mine {
        m.text.clone()
    } else {
        plain(&m.text)
    }
}
const GAP: f32 = 16.0;
const BAR: f32 = 34.0;
fn waits(st: &State, chat: &Chat, i: usize) -> bool {
    st.talk.busy == Some(chat.id) && i + 1 == chat.messages.len()
}
fn message_height(ui: &Ui, chat: &Chat, i: usize, w: f32) -> f32 {
    let m = &chat.messages[i];
    let text = words(m);
    if m.mine {
        return ui.p.height(&text, SIZE, 400, w - 88.0) + 18.0 + GAP;
    }
    let h = if text.is_empty() { 22.0 } else { ui.p.height(&text, SIZE, 400, w - 16.0) };
    h + if waits(ui.st, chat, i) { 0.0 } else { BAR } + GAP
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(chat) = current(st) else { return };
    let mut a = ui.p.area();
    for (i, m) in chat.messages.iter().enumerate() {
        let h = message_height(ui, chat, i, a.w);
        let mut r = a.cut_top(h);
        r.cut_bottom(GAP);
        let text = words(m);
        if m.mine {
            let wide = (ui.p.shared().measure(&text, SIZE, 400, Some(r.w - 88.0)).0.ceil() + 2.0).min(r.w - 88.0);
            let b = rect(r.right() - wide - 28.0, r.y, wide + 28.0, r.h);
            ui.p.fill(b, 16.0, c.accent.alpha(0.24));
            ui.para(&text, rect(b.x + 14.0, b.y + 9.0, wide, b.h), SIZE, c.text);
            continue;
        }
        let r = r.inset(4.0, 0.0);
        if text.is_empty() {
            ui.text(tr("Thinking…"), rect(r.x, r.y, r.w, 20.0), SIZE, 400, c.dim);
            continue;
        }
        let t = ui.para(&text, rect(r.x, r.y, r.w - 8.0, r.h), SIZE, if m.failed { c.warn } else { c.text });
        if waits(st, chat, i) {
            continue;
        }
        let b = rect(r.x - 4.0, r.y + t + 5.0, 0.0, 28.0);
        let (glyph, label, act) = if m.failed { (g::WINDOW, tr("Sign in to Claude Code"), Act::ClaudeSignIn) } else { (g::COPY, tr("Copy"), Act::Copy(text)) };
        // Other faults have nothing to sign in to.
        if m.failed && m.text != tr("Sign in to Claude Code first. Then ask again.") {
            continue;
        }
        let w = ui.p.measure(label, 12.0, 400) + 38.0;
        let b = rect(b.x, b.y, w, b.h);
        ui.p.icon(glyph, rect(b.x + 8.0, b.y, 14.0, b.h), 12.0, c.dim);
        ui.text(label, rect(b.x + 28.0, b.y, w - 28.0, b.h), 12.0, 400, c.dim);
        ui.spot(b, label, 9.0, act);
    }
    // The end is what `reveal` looks for.
    let end = ui.p.area().bottom();
    ui.out.show = Some(rect(0.0, end - 1.0, 0.0, 1.0));
}
