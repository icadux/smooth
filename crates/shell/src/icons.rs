//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image, wins};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// The picture of a game, for its place on the shelf, and one as wide as the panel.
pub const COVER: &str = "cover:";
pub const HERO: &str = "hero:";
/// Colours to put behind the icon of a game without a picture.
pub const POSTER: &str = "poster:";

/// Light from the corner in the colour of the icon, dark towards the bottom.
fn poster(icon: &Pixels) -> Pixels {
    const W: u32 = 48;
    const H: u32 = 72;
    let c = smooth_core::color::accent(&icon.rgba()).unwrap_or(smooth_core::color::rgb(0x8a93a6));
    let mut bgra = Vec::with_capacity((W * H * 4) as usize);
    for i in 0..W * H {
        let (x, y) = ((i % W) as f32 / W as f32, (i / W) as f32 / H as f32);
        let k = (0.92 - 0.35 * x - 0.62 * y).clamp(0.12, 0.9);
        bgra.extend([c.b, c.g, c.r].map(|v| (v * k * 255.0) as u8));
        bgra.push(255);
    }
    Pixels { w: W, h: H, bgra }
}

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(p) = key.strip_prefix(COVER) {
        return image::load(p, 480).ok();
    }
    if let Some(p) = key.strip_prefix(HERO) {
        return image::load(p, 1200).ok();
    }
    if let Some(p) = key.strip_prefix(POSTER) {
        return load(p, window).map(|i| poster(&i));
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe" && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| apps::icon(key, SIZE.load(Relaxed))).or_else(|| apps::sender_icon(key))
}
