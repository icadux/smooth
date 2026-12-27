//! Reading text off the screen: what is marked, or what can be seen in a rectangle the user draws. The picture never leaves
//! this computer; Windows itself recognizes the letters.
use crate::image::{from_hbitmap, Pixels};
use smooth_core::translate::{join, tidy, Line, MOST};
use std::cell::Cell;
use windows::core::*;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The text that is marked in the program in front, if it tells. May take a second.
pub fn marked() -> Option<String> {
    unsafe {
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        // A program that hangs is not waited for.
        let _ = ui.SetConnectionTimeout(400);
        let _ = ui.SetTransactionTimeout(400);
        let up = ui.ControlViewWalker().ok()?;
        for wait in [0, 350] {
            // Browsers, and what is made of one, only begin to tell once they have been asked.
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let Ok(at) = ui.GetFocusedElement() else { continue };
            if at.CurrentProcessId().ok()? as u32 == std::process::id() {
                return None;
            }
            if let Some(t) = marked_in(&up, at).filter(|t| !t.is_empty()) {
                return Some(t);
            }
        }
        None
    }
}
/// `None` if it cannot tell; empty if nothing is marked.
fn marked_in(up: &IUIAutomationTreeWalker, mut at: IUIAutomationElement) -> Option<String> {
    for _ in 0..6 {
        unsafe {
            if let Ok(t) = at.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                let all = t.GetSelection().ok()?;
                let mut out = String::new();
                for i in 0..all.Length().ok()? {
                    out += &all.GetElement(i).ok()?.GetText(MOST as i32).ok()?.to_string();
                }
                return Some(out.replace('\r', "\n").trim().to_string());
            }
            at = up.GetParentElement(&at).ok()?;
        }
    }
    None
}

/// The colour that is cut out of the veil.
const KEY: COLORREF = COLORREF(0x00ff00ff);
const EDGE: i32 = 2;
thread_local! {
    static FROM: Cell<Option<POINT>> = const { Cell::new(None) };
    static TO: Cell<POINT> = const { Cell::new(POINT { x: 0, y: 0 }) };
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}
fn between(a: POINT, b: POINT) -> RECT {
    RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }
}
fn chosen() -> Option<RECT> {
    FROM.get().map(|f| between(f, TO.get()))
}
fn wider(r: RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}
unsafe extern "system" fn veil(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let at = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
        match m {
            WM_LBUTTONDOWN => {
                FROM.set(Some(at));
                TO.set(at);
                SetCapture(h);
            }
            WM_MOUSEMOVE => {
                if let Some(old) = chosen() {
                    TO.set(at);
                    for r in [Some(old), chosen()].into_iter().flatten() {
                        let _ = InvalidateRect(Some(h), Some(&wider(r, EDGE + 1)), false);
                    }
                }
            }
            WM_LBUTTONUP if FROM.get().is_some() => {
                TO.set(at);
                TAKEN.set(true);
                PostQuitMessage(0);
            }
            // The right button and Esc mean no. So does losing the mouse to something else.
            WM_RBUTTONUP | WM_HOTKEY => PostQuitMessage(0),
            WM_CAPTURECHANGED if !TAKEN.get() => PostQuitMessage(0),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                if let Some(r) = chosen() {
                    // Nothing is painted twice, so nothing flickers.
                    let key = CreateSolidBrush(KEY);
                    FillRect(dc, &r, key);
                    let _ = DeleteObject(key.into());
                    ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
                    let e = wider(r, EDGE);
                    FillRect(dc, &e, HBRUSH(GetStockObject(WHITE_BRUSH).0));
                    ExcludeClipRect(dc, e.left, e.top, e.right, e.bottom);
                }
                FillRect(dc, &p.rcPaint, black);
                let _ = EndPaint(h, &p);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// Lets the user draw a rectangle on the screen: left, top, width, height. Blocks, so it needs a thread of its own.
pub fn region() -> Option<[i32; 4]> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = w!("SmoothVeil");
        // The second time it is there already.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(veil), hInstance: module.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_CROSS).ok()?, ..Default::default() });
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|i| GetSystemMetrics(i));
        FROM.set(None);
        TAKEN.set(false);
        let win = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!(""), WS_POPUP, x, y, w, h, None, None, Some(module.into()), None).ok()?;
        let _ = SetLayeredWindowAttributes(win, KEY, 110, LWA_ALPHA | LWA_COLORKEY);
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        let _ = RegisterHotKey(Some(win), 1, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let _ = UnregisterHotKey(Some(win), 1);
        let taken = TAKEN.get();
        TAKEN.set(true);
        let _ = ReleaseCapture();
        let _ = DestroyWindow(win);
        let r = chosen().filter(|r| taken && r.right - r.left > 5 && r.bottom - r.top > 5)?;
        Some([r.left + x, r.top + y, r.right - r.left, r.bottom - r.top])
    }
}

/// What is on the screen there. Small letters are made larger, which the recognizer likes.
fn picture([x, y, w, h]: [i32; 4]) -> Option<Pixels> {
    unsafe {
        // The veil has to be gone first.
        let _ = (DwmFlush(), DwmFlush());
        let most = OcrEngine::MaxImageDimension().ok()? as i32;
        let k = [3, 2].into_iter().find(|k| w.max(h) * k <= most.min(3000)).unwrap_or(1);
        let (tw, th) = ((w * k).min(most), (h * k).min(most));
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, tw, th);
        let old = SelectObject(dc, bmp.into());
        SetStretchBltMode(dc, HALFTONE);
        let ok = StretchBlt(dc, 0, 0, tw, th, Some(screen), x, y, w, h, SRCCOPY).as_bool();
        SelectObject(dc, old);
        let p = ok.then(|| from_hbitmap(bmp)).flatten();
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        p
    }
}
fn lines(engine: &OcrEngine, b: &SoftwareBitmap) -> Result<String> {
    let found = engine.RecognizeAsync(b)?.join()?;
    let mut out = vec![];
    for l in found.Lines()? {
        let (mut top, mut bottom) = (f32::MAX, 0f32);
        for w in l.Words()? {
            let r = w.BoundingRect()?;
            (top, bottom) = (top.min(r.Y), bottom.max(r.Y + r.Height));
        }
        out.push(Line { text: tidy(&l.Text()?.to_string()), top, height: bottom - top });
    }
    Ok(join(&out))
}
fn recognize(p: &Pixels) -> Result<String> {
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    // Every one of these also reads Latin letters, but only it knows its own.
    for l in OcrEngine::AvailableRecognizerLanguages()? {
        let tag = l.LanguageTag()?.to_string();
        if !["ja", "zh", "ko", "ru", "uk", "bg", "sr-Cyrl", "el", "ar"].iter().any(|t| tag.starts_with(t)) {
            continue;
        }
        let text = OcrEngine::TryCreateFromLanguage(&l).and_then(|e| lines(&e, &b)).unwrap_or_default();
        let (own, all) = text.chars().filter(|c| c.is_alphabetic()).fold((0, 0), |(o, n), c| (o + (c as u32 > 0x36f) as u32, n + 1));
        if own * 5 > all * 2 {
            return Ok(text);
        }
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(h!("en-US"))?))?;
    lines(&engine, &b)
}
/// The text in a rectangle of the screen; empty if there is none.
pub fn text_in(r: [i32; 4]) -> String {
    let mut t = picture(r).and_then(|p| recognize(&p).ok()).unwrap_or_default();
    if let Some((i, _)) = t.char_indices().nth(MOST) {
        t.truncate(i);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Draws a sentence and reads it back. Needs a language that Windows can recognize.
    #[test]
    #[ignore]
    fn letters_are_read() {
        // As in the program: in a thread that has been introduced to COM.
        let (tx, rx) = std::sync::mpsc::channel();
        crate::util::thread("read", move || tx.send(sentence()).unwrap());
        assert_eq!(rx.recv().unwrap(), "The enemy team is planting the spike so we should go back now.");
    }
    fn sentence() -> String {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let screen = GetDC(None);
            let bmp = CreateCompatibleBitmap(screen, 700, 90);
            SelectObject(dc, bmp.into());
            let font = CreateFontW(26, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            SelectObject(dc, font.into());
            FillRect(dc, &RECT { left: 0, top: 0, right: 700, bottom: 90 }, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            SetTextColor(dc, COLORREF(0xffffff));
            SetBkMode(dc, TRANSPARENT);
            for (i, t) in ["The enemy team is planting the spike", "so we should go back now."].iter().enumerate() {
                let _ = TextOutW(dc, 14, 10 + 34 * i as i32, &t.encode_utf16().collect::<Vec<_>>());
            }
            let p = from_hbitmap(bmp).unwrap();
            recognize(&p).unwrap()
        }
    }
}
