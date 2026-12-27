//! How much is left in what else runs on a battery: the mice and keyboards of Logitech and the keyboards of Aula, asked
//! through their receiver, the mice of Rapoo, which tell it by themselves, and whatever is connected over Bluetooth. Headsets
//! have a file of their own.
use crate::headset::{along, paths, Channel, Heard, Watch, LOGITECH};
use crate::Post;
use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Devices::Enumeration::{DeviceClass, DeviceInformation};

/// How often they are asked.
const PAUSE: Duration = Duration::from_secs(60);
/// How often it is looked for one that was not there. What sleeps gives no answer either, and is only woken by a hand.
const LOOK: Duration = Duration::from_secs(15);
/// They answer within a few milliseconds, or not at all.
const PATIENCE: Duration = Duration::from_millis(250);
/// Marks the answers that are meant for us and not for the program of the maker, which asks as well.
const US: u8 = 0x0b;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Headset,
    Keyboard,
    Mouse,
    Pen,
    Pad,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gear {
    pub kind: Kind,
    pub name: String,
    pub battery: u8,
    pub charging: bool,
}

/// What a device can tell about its battery, by the number of the feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// A percentage, the newer way.
    Unified,
    /// The older one.
    Level,
    Voltage,
}
/// What is on the other side of a receiver.
#[derive(Clone, Debug)]
struct Known {
    kind: Kind,
    name: String,
    way: Way,
    feature: u8,
}

fn battery(way: Way, a: &[u8]) -> Option<(u8, bool)> {
    let &[one, two, three, ..] = a else { return None };
    match way {
        Way::Unified => {
            // Some only know four steps.
            let steps = match two {
                8 => 90,
                4 => 50,
                2 => 20,
                _ => 5,
            };
            Some((if one > 0 { one.min(100) } else { steps }, (1..=3).contains(&three)))
        }
        // While it charges, some say zero.
        Way::Level => (one > 0).then_some((one.min(100), (1..=4).contains(&three))),
        Way::Voltage => {
            const CURVE: &[(u16, u8)] = &[(3500, 0), (3645, 5), (3715, 20), (3763, 30), (3811, 50), (3922, 75), (4186, 100)];
            Some((along(CURVE, u16::from_be_bytes([one, two])), three & 0x80 != 0))
        }
    }
}
fn kind(n: u8) -> Kind {
    match n {
        0 | 2 => Kind::Keyboard,
        3..=5 => Kind::Mouse,
        8 => Kind::Headset,
        _ => Kind::Other,
    }
}

/// One question to one device. `None` if it is not there, sleeps, or does not know that.
fn ask(c: &Channel, device: u8, feature: u8, function: u8, with: &[u8]) -> Result<Option<Vec<u8>>> {
    let tag = function << 4 | US;
    let mut q = vec![0x11, device, feature, tag];
    q.extend(with);
    c.send(&q)?;
    let end = Instant::now() + PATIENCE;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let Heard::Report(r) = c.next(None, left)? else { break };
        match *r {
            [0x11, d, 0xff | 0x8f, f, t, ..] if (d, f, t) == (device, feature, tag) => return Ok(None),
            [0x11, d, f, t, ..] if (d, f, t) == (device, feature, tag) => return Ok(Some(r[4..].to_vec())),
            _ => {}
        }
    }
    Ok(None)
}
fn meet(c: &Channel, device: u8) -> Result<Option<Known>> {
    let find = |id: u16| -> Result<Option<u8>> { Ok(ask(c, device, 0, 0, &id.to_be_bytes())?.map(|a| a[0])) };
    // Without an answer to the first nobody is there.
    let Some(first) = find(0x1004)? else { return Ok(None) };
    let (way, feature) = if first != 0 {
        (Way::Unified, first)
    } else if let Some(f) = find(0x1000)?.filter(|f| *f != 0) {
        (Way::Level, f)
    } else if let Some(f) = find(0x1001)?.filter(|f| *f != 0) {
        (Way::Voltage, f)
    } else {
        return Ok(None);
    };
    let Some(names) = find(0x0005)?.filter(|f| *f != 0) else { return Ok(None) };
    let long = ask(c, device, names, 0, &[])?.map_or(0, |a| a[0]) as usize;
    let mut name = vec![];
    while name.len() < long {
        let Some(a) = ask(c, device, names, 1, &[name.len() as u8])? else { return Ok(None) };
        name.extend(a);
    }
    name.truncate(long);
    let Some(k) = ask(c, device, names, 2, &[])? else { return Ok(None) };
    Ok(Some(Known { kind: kind(k[0]), name: short(&String::from_utf8_lossy(&name)), way, feature }))
}
/// What it is called without what everybody can see.
fn short(name: &str) -> String {
    const EXTRA: [&str; 8] = ["logitech", "wireless", "lightspeed", "mechanical", "gaming", "keyboard", "mouse", "rgb"];
    let v: Vec<&str> = name.trim_matches(['\0', ' ']).split_whitespace().filter(|w| !EXTRA.contains(&w.to_lowercase().as_str())).collect();
    if v.is_empty() {
        name.trim_matches(['\0', ' ']).into()
    } else {
        v.join(" ")
    }
}

fn is_at(path: &str, vendor: u16, product: u16) -> bool {
    path.to_lowercase().contains(&format!("vid_{vendor:04x}&pid_{product:04x}"))
}

/// A mouse of Rapoo. It says how it stands now and then, so it is only listened to and never asked.
struct Rapoo {
    name: &'static str,
    product: u16,
    /// How long a report is, and how it begins.
    long: u16,
    head: &'static [u8],
    /// Where the state is. The percentage comes after it.
    at: usize,
}
const RAPOO: u16 = 0x24ae;
static MICE: &[Rapoo] = &[Rapoo { name: "Rapoo VT3 MAX", product: 0x1417, long: 19, head: &[0x07, 0x20], at: 7 }, Rapoo { name: "Rapoo MT760", product: 0x186a, long: 8, head: &[0xbb, 0xb0], at: 5 }];
impl Rapoo {
    fn read(&self, r: &[u8]) -> Option<Gear> {
        let &[state, level, ..] = r.strip_prefix(self.head)?.get(self.at - self.head.len()..)? else { return None };
        // 1 is on battery, 2 charges slowly, 3 fast.
        ((1..=3).contains(&state) && level <= 100).then(|| Gear { kind: Kind::Mouse, name: self.name.into(), battery: level, charging: state > 1 })
    }
}
/// It stays open, so that Windows keeps what is said between two rounds.
struct Listened {
    channel: Channel,
    mouse: &'static Rapoo,
    last: Option<Gear>,
}
impl Listened {
    /// The newest of what was said since the last time. An error means that it was unplugged.
    fn hear(&mut self) -> Result<()> {
        for _ in 0..64 {
            let Heard::Report(r) = self.channel.next(None, Duration::ZERO)? else { break };
            self.last = self.mouse.read(&r).or(self.last.take());
        }
        Ok(())
    }
}

/// The receiver of Compx, which many makers put their name on. Only questions are ever sent.
const COMPX: (u16, u16) = (0x3554, 0xfa09);
/// The keyboard answers over the air, so it takes longer.
const AIR: Duration = Duration::from_millis(500);
fn compx_question(what: u8) -> [u8; 20] {
    let mut q = [0; 20];
    (q[0], q[1], q[2]) = (0x13, what, 1);
    q[19] = q.iter().fold(0, |a: u8, b| a.wrapping_add(*b));
    q
}
/// What the answer carries. The fifth byte says how much that is.
fn compx_answer(what: u8, r: &[u8]) -> Option<&[u8]> {
    let (sum, rest) = r.split_last()?;
    let right = r.len() == 20 && r.starts_with(&[0x13, what]) && rest.iter().fold(0, |a: u8, b| a.wrapping_add(*b)) == *sum;
    // The question itself may come back, with nothing in it.
    rest.get(5..5 + (r.get(4)? & 0x0f) as usize).filter(|d| right && !d.is_empty())
}
fn compx_battery(d: &[u8]) -> Option<(u8, bool)> {
    let &[level @ 0..=100, state, ..] = d else { return None };
    Some((level, state & 0x10 != 0))
}
/// The receiver is the same for all, but the keyboard knows its model.
fn compx_name(d: &[u8]) -> &'static str {
    match d {
        [_, _, _, _, 0x00, 0xcd, ..] => "AULA F75",
        [_, _, _, _, 0x01, 0x58, ..] => "AULA F99 Pro",
        _ => smooth_core::i18n::tr("Keyboard"),
    }
}
fn compx_ask(c: &Channel, what: u8) -> Result<Option<Vec<u8>>> {
    c.send(&compx_question(what))?;
    let end = Instant::now() + AIR;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let Heard::Report(r) = c.next(None, left)? else { break };
        if let Some(d) = compx_answer(what, &r) {
            return Ok(Some(d.to_vec()));
        }
    }
    Ok(None)
}
/// `None` while it sleeps or is off.
fn compx(c: &Channel, known: Option<&Gear>) -> Result<Option<Gear>> {
    let Some((battery, charging)) = compx_ask(c, 0x4a)?.and_then(|d| compx_battery(&d)) else { return Ok(None) };
    let name = match known {
        Some(g) => g.name.clone(),
        None => match compx_ask(c, 0x05)? {
            Some(d) => compx_name(&d).into(),
            None => return Ok(None),
        },
    };
    Ok(Some(Gear { kind: Kind::Keyboard, name, battery, charging }))
}

/// The channels of Logitech with the long reports, headsets aside.
fn receivers() -> Vec<String> {
    let id = format!("vid_{LOGITECH:04x}&");
    paths().into_iter().filter(|p| p.to_lowercase().contains(&id) && !crate::headset::is_one(p)).collect()
}
fn guess(name: &str) -> Kind {
    let n = name.to_lowercase();
    let has = |v: &[&str]| v.iter().any(|w| n.contains(w));
    if has(&["mouse", "mx master", "mx anywhere", "trackball"]) {
        Kind::Mouse
    } else if has(&["keyboard", "teclado", "keys", "keychron"]) {
        Kind::Keyboard
    } else if has(&["controller", "gamepad", "joy-con", "8bitdo"]) {
        Kind::Pad
    } else if has(&["pen", "stylus"]) {
        Kind::Pen
    } else {
        Kind::Other
    }
}
/// What is connected over Bluetooth and does not play sound.
fn bluetooth() -> Vec<Gear> {
    let told: Vec<_> = crate::net::paired().into_iter().filter(|d| d.connected).filter_map(|d| Some((d.name, d.battery?))).collect();
    if told.is_empty() {
        return vec![];
    }
    let sounds = || -> Result<Vec<String>> { DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::AudioRender)?.join()?.into_iter().map(|d| Ok(d.Name()?.to_string())).collect() };
    let sounds = sounds().unwrap_or_default();
    told.into_iter().filter(|(n, _)| !sounds.iter().any(|s| s.contains(n.as_str()))).map(|(name, battery)| Gear { kind: guess(&name), name, battery, charging: false }).collect()
}

/// Everybody behind these receivers, by path and number.
#[derive(Default)]
struct Round {
    known: HashMap<(String, u8), (Known, Option<Gear>)>,
    /// The mice of Rapoo, by path.
    mice: HashMap<String, Listened>,
    /// The keyboards behind a receiver of Compx, by path.
    keyboards: HashMap<String, Gear>,
    /// Behind some receiver nobody has answered yet.
    quiet: bool,
}
impl Round {
    fn go(&mut self) -> Vec<Gear> {
        let all = receivers();
        self.known.retain(|(p, _), _| all.contains(p));
        self.quiet = false;
        for path in all {
            let Some(c) = Channel::hidpp(&path) else { continue };
            // An error means that it was unplugged in the middle.
            let _ = self.one(&path, &c);
            self.quiet |= !self.known.iter().any(|((p, _), (_, g))| *p == path && g.is_some());
        }
        self.others();
        let mut v: Vec<Gear> = self.known.values().filter_map(|k| k.1.clone()).collect();
        v.extend(self.mice.values().filter_map(|m| m.last.clone()));
        v.extend(self.keyboards.values().cloned());
        v.extend(bluetooth());
        v.sort_by(|a, b| (a.kind as u8, &a.name).cmp(&(b.kind as u8, &b.name)));
        // By cable and by receiver at once it is still one.
        v.dedup_by(|a, b| a.kind == b.kind && a.name == b.name);
        v
    }
    /// Those that are not of Logitech. One that is silent is no reason to ask everybody more often.
    fn others(&mut self) {
        let all = paths();
        self.mice.retain(|p, m| all.contains(p) && m.hear().is_ok());
        self.keyboards.retain(|p, _| all.contains(p));
        for path in all {
            if let Some(mouse) = MICE.iter().find(|m| is_at(&path, RAPOO, m.product)).filter(|_| !self.mice.contains_key(&path)) {
                if let Some(channel) = Channel::of(&path, 0xff00, mouse.long) {
                    self.mice.insert(path, Listened { channel, mouse, last: None });
                }
            } else if is_at(&path, COMPX.0, COMPX.1) {
                let Some(c) = Channel::of(&path, 0xff02, 20) else { continue };
                match compx(&c, self.keyboards.get(&path)) {
                    Ok(Some(g)) => _ = self.keyboards.insert(path, g),
                    // It sleeps, with as much as it had.
                    _ => {
                        if let Some(g) = self.keyboards.get_mut(&path) {
                            g.charging = false;
                        }
                    }
                }
            }
        }
    }
    fn one(&mut self, path: &str, c: &Channel) -> Result<()> {
        // A device on a cable is 0xff, those behind a receiver are counted.
        for n in [0xff, 1, 2, 3, 4, 5, 6] {
            let key = (path.to_string(), n);
            if !self.known.contains_key(&key) {
                let Some(k) = meet(c, n)? else { continue };
                self.known.insert(key.clone(), (k, None));
            }
            let Some((k, last)) = self.known.get_mut(&key) else { continue };
            let function = if k.way == Way::Unified { 1 } else { 0 };
            match ask(c, n, k.feature, function, &[])?.and_then(|a| battery(k.way, &a)) {
                Some((battery, charging)) => *last = Some(Gear { kind: k.kind, name: k.name.clone(), battery, charging }),
                // It sleeps, with as much as it had.
                None => {
                    if let Some(g) = last {
                        g.charging = false;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Reports every change, for as long as the result is kept.
pub fn watch(post: Post<Vec<Gear>>) -> Result<Watch> {
    let w = Watch::new()?;
    let (over, wake) = w.ends();
    crate::util::thread("gear", move || {
        let (mut round, mut last) = (Round::default(), None);
        while !over.load(SeqCst) {
            let now = round.go();
            let pause = if now.is_empty() || round.quiet { LOOK } else { PAUSE };
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                post(now);
            }
            wake.wait(pause);
        }
    });
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batteries_are_read_in_all_three_ways() {
        assert_eq!(battery(Way::Unified, &[63, 4, 0, 0]), Some((63, false)));
        assert_eq!(battery(Way::Unified, &[0, 2, 1, 0]), Some((20, true)));
        assert_eq!(battery(Way::Level, &[40, 20, 0]), Some((40, false)));
        assert_eq!(battery(Way::Level, &[0, 0, 1]), None);
        assert_eq!(battery(Way::Voltage, &[0x0E, 0xE3, 0x80]), Some((50, true)));
        assert_eq!(battery(Way::Voltage, &[1]), None);
    }
    #[test]
    fn mice_of_rapoo_tell_by_themselves() {
        // As two of them said it.
        let vt3 = [0x07, 0x20, 0, 0xe8, 3, 0xe8, 3, 1, 0x64, 0, 4, 0x84, 1, 0x17, 0x46, 0, 2, 2, 0xb7];
        let mt760 = [0xbb, 0xb0, 2, 0, 0, 1, 0x5e, 4];
        let say = |m: usize, r: &[u8]| MICE[m].read(r).map(|g| (g.battery, g.charging));
        assert_eq!(say(0, &vt3), Some((100, false)));
        assert_eq!(say(1, &mt760), Some((94, false)));
        assert_eq!(say(1, &[0xbb, 0xb0, 2, 0, 0, 3, 40, 4]), Some((40, true)));
        // Another report, a state nobody knows, and one that is cut off.
        assert_eq!(say(1, &vt3), None);
        assert_eq!(say(1, &[0xbb, 0xb0, 2, 0, 0, 0, 40, 4]), None);
        assert_eq!(say(1, &mt760[..6]), None);
        assert_eq!(say(0, &[]), None);
    }
    #[test]
    fn the_receiver_of_compx_is_asked() {
        // As an Aula F75 said it.
        let mut r = [0x13, 0x4a, 1, 0, 2, 0x5c, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xcc];
        assert_eq!(compx_answer(0x4a, &r).and_then(compx_battery), Some((92, true)));
        assert_eq!(compx_answer(0x05, &r), None);
        r[5] = 50;
        assert_eq!(compx_answer(0x4a, &r), None);
        assert_eq!(compx_answer(0x4a, &compx_question(0x4a)), None);
        assert_eq!(compx_answer(0x4a, &[0x13]), None);
        assert_eq!(compx_battery(&[80, 1]), Some((80, false)));
        assert_eq!(compx_name(&[3, 0, 0, 0, 0, 0xcd, 1]), "AULA F75");
    }
    #[test]
    fn names_are_short() {
        assert_eq!(short("G915 TKL LIGHTSPEED Wireless RGB Mechanical Gaming Keyboard"), "G915 TKL");
        assert_eq!(short("Wireless Mouse\0"), "Wireless Mouse");
        assert_eq!(guess("Xbox Wireless Controller"), Kind::Pad);
    }
    /// What there is on this PC.
    #[test]
    #[ignore]
    fn print_gear() {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::util::thread("test", move || {
            let t = Instant::now();
            let mut r = Round::default();
            tx.send((r.go(), t.elapsed())).unwrap();
            // Mice of Rapoo take their time.
            for _ in 0..4 {
                std::thread::sleep(Duration::from_secs(12));
                let t = Instant::now();
                tx.send((r.go(), t.elapsed())).unwrap();
            }
        });
        for x in rx {
            println!("{x:?}");
        }
    }
}
