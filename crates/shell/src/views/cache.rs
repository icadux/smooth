//! Emptying caches: what there is, how much it takes, and what may go.
use crate::state::*;
use crate::ui::*;
use smooth_core::cleanup::{Kind, KINDS};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const ROW: f32 = 54.0;
const PAD: f32 = 22.0;
const FOOT: f32 = 90.0;
pub const SIZE: (f32, f32) = (500.0, PAD * 2.0 + 58.0 + ROW * KINDS as f32 + FOOT);

fn words(k: Kind) -> (&'static str, &'static str) {
    match k {
        Kind::Temp => (tr("Temporary files"), tr("Older than a day; what is in use stays")),
        Kind::Remotion => (tr("Leftovers of Remotion renders"), tr("From renders that are over")),
        Kind::Adobe => (tr("After Effects and Premiere"), tr("They build it again, so the next preview is slower")),
        Kind::Browser => (tr("Browsers"), tr("Only those that are closed; you stay signed in")),
        Kind::Thumbnails => (tr("Pictures of files in Explorer"), tr("Restarts Explorer; open folders close")),
        Kind::Shaders => (tr("Graphics cache"), tr("Games may stutter the first time")),
        Kind::RecycleBin => (tr("Recycle bin"), tr("Gone for good")),
    }
}

/// Which rows are ticked and may be.
pub fn chosen(st: &State) -> [bool; KINDS] {
    let s = &st.cache;
    std::array::from_fn(|i| s.picked[i] && !(s.busy.is_some() && Kind::ALL[i].needs_quiet()))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.cache;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(46.0);
    a.cut_top(12.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(tr("Clean up"), rect(head.x, head.y, head.w, 26.0), 19.0, 600, c.text);
    let sub = match s.busy {
        Some(b) => tr("{} is open, so some things have to wait").replace("{}", b),
        None => tr("Nothing is removed until you say so").into(),
    };
    ui.text(&sub, rect(head.x, head.y + 26.0, head.w, 18.0), 12.5, 400, if s.busy.is_some() { c.warn } else { c.dim });
    let on = chosen(st);
    for (i, k) in Kind::ALL.into_iter().enumerate() {
        let r = a.cut_top(ROW).inset(0.0, 3.0);
        let wait = s.busy.is_some() && k.needs_quiet();
        ui.p.fill(r, 14.0, if on[i] { c.accent.alpha(0.16) } else { c.card });
        let mut q = r.inset(14.0, 0.0);
        let b = q.cut_left(22.0).center(20.0, 20.0);
        ui.p.fill(b, 6.0, if on[i] { c.accent } else { c.track });
        if on[i] {
            ui.p.icon(g::CHECK, b, 12.0, c.on_accent);
        }
        q.cut_left(12.0);
        let size = s.sizes.map_or("…".into(), |v| bytes(v[i]));
        ui.right(&size, q.cut_right(84.0), 13.0, 600, if wait { c.faint } else { c.text });
        let (title, sub) = words(k);
        ui.text(title, rect(q.x, q.y + 6.0, q.w, 19.0), 13.0, 600, if wait { c.dim } else { c.text });
        ui.text(if wait { tr("Waits until it is closed") } else { sub }, rect(q.x, q.y + 25.0, q.w, 17.0), 11.5, 400, c.dim);
        if !wait && !s.cleaning {
            let spot = ui.spot(r, title, 14.0, Act::CachePick(i));
            spot.role = Role::Toggle(on[i]);
            spot.detail = size;
        }
    }
    a.cut_top(14.0);
    let total: u64 = s.sizes.map_or(0, |v| v.iter().zip(on).filter(|x| x.1).map(|x| x.0).sum());
    let mut row = a.cut_top(38.0);
    let go: Rect = row.cut_right(190.0);
    row.cut_right(12.0);
    let line = match s.freed {
        _ if s.cleaning => tr("Cleaning…").into(),
        Some(n) => tr("{} freed").replace("{}", &bytes(n)),
        None if s.sizes.is_none() => tr("Measuring…").into(),
        None => String::new(),
    };
    ui.text(&line, row, 13.0, 600, if s.freed.is_some() && !s.cleaning { c.good } else { c.dim });
    let label = if total > 0 { tr("Clean {}").replace("{}", &bytes(total)) } else { tr("Clean").into() };
    if total > 0 && !s.cleaning {
        ui.button(go, Some(g::DELETE), &label, crate::ui::Kind::Primary, Act::CacheClean);
    } else {
        ui.p.fill(go, 14.0, c.track);
        ui.center(&label, go, 13.0, 600, c.faint);
    }
    a.cut_top(8.0);
    let w = ui.p.measure(tr("Windows Update leftovers: open Windows' own cleaner"), 12.0, 400);
    let r = a.cut_top(28.0);
    let r = rect(r.x, r.y, (w + 16.0).min(r.w), r.h);
    ui.text(tr("Windows Update leftovers: open Windows' own cleaner"), r.inset(8.0, 0.0), 12.0, 400, c.accent);
    ui.spot(r, tr("Windows Update leftovers: open Windows' own cleaner"), 9.0, Act::Url("cleanmgr.exe".into()));
}
