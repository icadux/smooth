//! How much is left in a wireless headset.
//!
//! Windows only knows that of those with Bluetooth. One with a receiver of its own is asked through the receiver, in the
//! language of its maker. The questions and answers come from HeadsetControl, and the way of asking from the taskbar Solis, both under
//! the GPL-3.0: <https://github.com/Sapd/HeadsetControl>.
//! Nothing is ever changed on a headset.
use crate::util::thread;
use crate::Post;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Error, Result, HSTRING, PCWSTR};
use windows::Devices::Enumeration::{DeviceClass, DeviceInformation};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// How long an answer may take.
const PATIENCE: Duration = Duration::from_millis(1000);
/// How often it is asked. Most receivers also speak up by themselves.
const PAUSE: Duration = Duration::from_secs(60);
/// How often one that is not there is looked for.
const LOOK: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub name: String,
    pub on: bool,
    /// Some do not tell while they charge.
    pub battery: Option<u8>,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Off,
    On(Option<u8>),
    Charging(Option<u8>),
    /// It is on; go on with the next question.
    Next,
}
use Answer::{Charging, Next, Off, On};

/// A question, and what reads the answer: `None` if a report has nothing to do with it.
type Step = (&'static [u8], fn(&[u8]) -> Option<Answer>);

#[derive(Clone, Copy)]
enum Talk {
    Steps(&'static [Step]),
    /// The first two questions wake the receiver and get no answer.
    CorsairV2,
    /// An old receiver of HyperX that wants its input report read first.
    Kingston,
    /// The newer ones of Logitech, with the start of the frame.
    Centurion(&'static [u8]),
}

struct Model {
    name: &'static str,
    vendor: u16,
    products: &'static [u16],
    /// The USB interface; empty for Logitech, where it differs.
    interface: Option<u8>,
    /// The usage page of the right channel, where an interface has several.
    page: Option<u16>,
    talk: Talk,
}

const STEEL: u16 = 0x1038;
pub(crate) const LOGITECH: u16 = 0x046d;
const CORSAIR: u16 = 0x1b1c;
const HP: u16 = 0x03f0;
const KINGSTON: u16 = 0x0951;
const SONY: u16 = 0x054c;

const NOVA: &[u8] = &[0, 0xB0];
/// The length of a long report of Logitech, by which the right channel is known.
const HIDPP: u16 = 20;

const fn steel(name: &'static str, products: &'static [u16], interface: u8, page: Option<u16>, steps: &'static [Step]) -> Model {
    Model { name, vendor: STEEL, products, interface: Some(interface), page, talk: Talk::Steps(steps) }
}

const fn logitech(name: &'static str, products: &'static [u16], steps: &'static [Step]) -> Model {
    Model { name, vendor: LOGITECH, products, interface: None, page: None, talk: Talk::Steps(steps) }
}

const fn centurion(name: &'static str, products: &'static [u16], head: &'static [u8]) -> Model {
    Model { name, vendor: LOGITECH, products, interface: None, page: Some(0xffa0), talk: Talk::Centurion(head) }
}

const fn hyperx(name: &'static str, vendor: u16, products: &'static [u16], interface: Option<u8>, page: Option<u16>, talk: Talk) -> Model {
    Model { name, vendor, products, interface, page, talk }
}

static MODELS: &[Model] = &[
    steel("Arctis Nova 5", &[0x2232, 0x2253], 3, Some(0xffc0), &[(NOVA, nova_5)]),
    steel("Arctis Nova 3 Wireless", &[0x2269, 0x226d], 3, Some(0xffc0), &[(NOVA, nova_5)]),
    steel("Arctis Nova 7", &[0x2202, 0x2206, 0x220a, 0x223a, 0x227a, 0x22a4], 3, Some(0xffc0), &[(NOVA, nova_7_steps)]),
    steel("Arctis Nova 7", &[0x22a1, 0x227e, 0x2258, 0x229e, 0x22ad, 0x22a9, 0x22a5, 0x22a7, 0x2298], 3, Some(0xffc0), &[(NOVA, nova_7)]),
    steel("Arctis Nova Pro Wireless", &[0x12e0, 0x12e5], 4, None, &[(&[0x06, 0xB0], nova_pro)]),
    steel("Arctis Nova Pro Omni", &[0x2290], 3, Some(0xffc0), &[(&[0x01, 0xB0], nova_omni)]),
    steel("Arctis GameBuds", &[0x230a], 3, Some(0xffc0), &[(NOVA, gamebuds)]),
    steel("Arctis 7+", &[0x220e, 0x2212, 0x2216, 0x2236], 3, Some(0xffc0), &[(NOVA, arctis_7_plus)]),
    steel("Arctis 7", &[0x1260, 0x12ad, 0x1252, 0x1280], 5, Some(0xff43), &[(&[0x06, 0x18], arctis_7)]),
    steel("Arctis 1 Wireless", &[0x12b3, 0x12b6, 0x12d7, 0x12d5], 3, Some(0xff43), &[(&[0x06, 0x12], arctis_1)]),
    steel("Arctis 9", &[0x12c2, 0x12c4], 0, None, &[(&[0, 0x20], arctis_9)]),
    steel("Arctis Pro Wireless", &[0x1290], 0, None, &[(&[0x41, 0xAA], arctis_pro_link), (&[0x40, 0xAA], arctis_pro)]),
    logitech("Logitech G533", &[0x0a66], &[(&[0x11, 0xff, 0x07, 0x01], hidpp::<0x07, 0x01>)]),
    logitech("Logitech G535", &[0x0ac4], &[(&[0x11, 0xff, 0x05, 0x0d], hidpp::<0x05, 0x0d>)]),
    logitech("Logitech G733", &[0x0ab5, 0x0afe, 0x0b1f], &[(&[0x11, 0xff, 0x08, 0x0a], hidpp::<0x08, 0x0a>)]),
    logitech("Logitech G933", &[0x0a5b], &[(&[0x11, 0xff, 0x08, 0x0a], hidpp::<0x08, 0x0a>)]),
    logitech("Logitech G935", &[0x0a87], &[(&[0x11, 0xff, 0x08, 0x0a], hidpp::<0x08, 0x0a>)]),
    logitech("Logitech G PRO X", &[0x0aa7, 0x0aaa, 0x0aba, 0x0afb, 0x0afc], &[(&[0x11, 0xff, 0x06, 0x0d], hidpp::<0x06, 0x0d>)]),
    Model { name: "Astro A50", vendor: LOGITECH, products: &[0x0b1c], interface: Some(8), page: Some(0xff32), talk: Talk::Steps(&[(&[0x02, 0x0c, 3, 0, 0x06, 0x0c], a50)]) },
    centurion("Logitech PRO X 2", &[0x0af7], &[0x51]),
    centurion("Logitech PRO X 3", &[0x0b45], &[0x50, 0x23]),
    centurion("Logitech G522", &[0x0b18], &[0x50, 0x23]),
    centurion("Logitech G325", &[0x0b21], &[0x50, 0x23]),
    hyperx("HyperX Cloud II", HP, &[0x0696, 0x018b], None, Some(0xff90), Talk::Steps(&[(&[0x06, 0xff, 0xbb, 0x02], cloud_2)])),
    hyperx("HyperX Cloud II", KINGSTON, &[0x1718], None, None, Talk::Kingston),
    hyperx("HyperX Cloud Flight", KINGSTON, &[0x16c4, 0x1723], None, None, Talk::Steps(&[(&[0x21, 0xff, 0x05], cloud_flight)])),
    hyperx("HyperX Cloud Alpha", HP, &[0x098d], None, None, Talk::Steps(&[(&[0x21, 0xbb, 0x03], alpha_link), (&[0x21, 0xbb, 0x0c], alpha_charging), (&[0x21, 0xbb, 0x0b], alpha)])),
    hyperx("HyperX Cloud Alpha 2", HP, &[0x08be], Some(2), Some(0xff13), Talk::Steps(&[(&[0x52, 0x01], alpha_2_link), (&[0x50, 0x02], alpha_2)])),
    hyperx("HyperX Cloud III S", HP, &[0x02cc], Some(3), None, Talk::Steps(&[(&[0x0c, 2, 3, 1, 0, 0x02], cloud_3_link), (&[0x0c, 2, 3, 1, 0, 0x06], cloud_3)])),
    Model {
        name: "Corsair VOID / HS70",
        vendor: CORSAIR,
        products: &[0x1b27, 0x0a14, 0x0a16, 0x0a17, 0x0a1d, 0x0a1a, 0x1b2a, 0x1b23, 0x1b29, 0x0a55, 0x0a51, 0x0a52, 0x0a38, 0x0a4f, 0x0a2b, 0x0a75, 0x0a56],
        interface: Some(3),
        page: Some(0xffc5),
        talk: Talk::Steps(&[(&[0xC9, 0x64], corsair_void)]),
    },
    Model { name: "Corsair Virtuoso", vendor: CORSAIR, products: &[0x0a64, 0x0a3e], interface: Some(3), page: Some(0xff42), talk: Talk::Steps(&[(&[0x02, 0x09, 0x02, 0x0f], corsair)]) },
    Model { name: "Corsair Wireless", vendor: CORSAIR, products: &[0x2a08, 0x2a02, 0x0a97], interface: Some(4), page: None, talk: Talk::CorsairV2 },
    Model {
        name: "Sony INZONE",
        vendor: SONY,
        products: &[0x0ebf, 0x0fa8],
        interface: None,
        page: Some(0xff04),
        talk: Talk::Steps(&[(&[2, 12, 1, 0, 0xFC, 8, 0x96, 0xC3, 0x41, 4, 1, 2, 0, 0xA1], inzone)]),
    },
];

/// Those that give a percentage mostly say zero while they are off.
fn percent(level: u8) -> Answer {
    if level == 0 {
        Off
    } else {
        On(Some(level.min(100)))
    }
}

/// Those with four steps.
fn quarters(level: u8) -> Answer {
    On(Some(level.min(4) * 25))
}

fn nova_5(data: &[u8]) -> Option<Answer> {
    let [0xB0, link, _, battery, ..] = *data else { return None };
    Some(if link == 2 { Off } else { On(Some(battery.min(100))) })
}

fn nova_7(data: &[u8]) -> Option<Answer> {
    let [0xB0, _, battery, link, ..] = *data else { return None };
    Some(if link == 0 { Off } else { On(Some(battery.min(100))) })
}

fn nova_7_steps(data: &[u8]) -> Option<Answer> {
    let [0xB0, _, battery, link, ..] = *data else { return None };
    Some(if link == 0 { Off } else { quarters(battery) })
}

fn arctis_7_plus(data: &[u8]) -> Option<Answer> {
    let [0xB0, link, battery, ..] = *data else { return None };
    Some(if link == 1 { Off } else { quarters(battery) })
}

fn gamebuds(data: &[u8]) -> Option<Answer> {
    let [0xB0, _, _, left, right, left_battery, right_battery, ..] = *data else { return None };
    // One in its case does not count; the lower one is shown.
    let lowest = [(left, left_battery), (right, right_battery)].into_iter().filter(|(state, _)| *state == 3).map(|(_, battery)| battery.min(100)).min();
    Some(lowest.map_or(Off, |battery| On(Some(battery))))
}

fn nova_pro(data: &[u8]) -> Option<Answer> {
    if !data.starts_with(&[0x06, 0xB0]) || data.len() < 16 {
        return None;
    }
    Some(if data[15] == 1 { Off } else { On(Some((data[6].min(8) as u16 * 100 / 8) as u8)) })
}

fn nova_omni(data: &[u8]) -> Option<Answer> {
    if !data.starts_with(&[0x01, 0xB0]) || data.len() < 16 || data[6] > 100 {
        return None;
    }
    Some(if data[15] == 1 { Off } else { On(Some(data[6])) })
}

fn arctis_1(data: &[u8]) -> Option<Answer> {
    let [0x06, 0x12, link, battery, ..] = *data else { return None };
    Some(if link == 1 { Off } else { On(Some(battery.min(100))) })
}

fn arctis_7(data: &[u8]) -> Option<Answer> {
    let [0x06, 0x18, battery, ..] = *data else { return None };
    Some(percent(battery))
}

fn arctis_9(data: &[u8]) -> Option<Answer> {
    let [0x20, _, _, battery, ..] = *data else { return None };
    Some(percent((battery.saturating_sub(0x64).min(0x36) as u16 * 100 / 0x36) as u8))
}

fn arctis_pro_link(data: &[u8]) -> Option<Answer> {
    match *data.first()? {
        2 => Some(Off),
        4 => Some(Next),
        _ => None,
    }
}

fn arctis_pro(data: &[u8]) -> Option<Answer> {
    data.first().filter(|level| **level <= 4).map(|level| quarters(*level))
}

/// Logitech tells the voltage; the way the model runs down makes a percentage of it.
fn hidpp<const FEATURE: u8, const FUNCTION: u8>(data: &[u8]) -> Option<Answer> {
    let curve: &[(u16, u8)] = match FEATURE {
        0x05 => &[(3310, 0), (3664, 5), (3730, 20), (3766, 30), (3817, 50), (4175, 100)],
        0x06 => &[(3320, 0), (3670, 5), (3740, 20), (3780, 30), (3830, 50), (4150, 100)],
        0x07 => &[(3330, 0), (3680, 5), (3750, 20), (3790, 30), (3850, 50), (4200, 100)],
        _ => &[(3150, 0), (3300, 5), (3500, 10), (3650, 20), (3750, 40), (3850, 60), (3950, 80), (4100, 100)],
    };
    match *data {
        [0x11, _, 0x8F | 0xFF, feature, function, ..] if (feature, function) == (FEATURE, FUNCTION) => Some(Off),
        [0x11, _, feature, function, high, low, ..] if (feature, function) == (FEATURE, FUNCTION) => {
            let volts = u16::from_be_bytes([high, low]);
            Some(if volts < curve[0].0 { Off } else { On(Some(along(curve, volts))) })
        }
        _ => None,
    }
}

fn a50(data: &[u8]) -> Option<Answer> {
    let [0x02, 0x0c, _, _, 0x06, _, battery @ 0..=100, _, docked, ..] = *data else { return None };
    Some(if docked != 0 { Charging(Some(battery)) } else { percent(battery) })
}

pub(crate) fn along(curve: &[(u16, u8)], volts: u16) -> u8 {
    for pair in curve.windows(2) {
        let ((low, from), (high, to)) = (pair[0], pair[1]);
        if volts <= high {
            let share = volts.saturating_sub(low) as u32 * (to - from) as u32 / (high - low) as u32;
            return from + share as u8;
        }
    }
    100
}

fn cloud_2(data: &[u8]) -> Option<Answer> {
    let [0x06, 0xff, 0xbb, 0x02, _, _, _, battery, ..] = *data else { return None };
    Some(percent(battery))
}

fn cloud_2_old(data: &[u8]) -> Option<Answer> {
    let [0x0b, _, 0xbb, 0x02, _, _, _, battery, ..] = *data else { return None };
    Some(percent(battery))
}

fn cloud_flight(data: &[u8]) -> Option<Answer> {
    let [0x21, 0xff, 0x05, high, low, ..] = *data else { return None };
    let volts = u16::from_be_bytes([high, low]);
    Some(match volts {
        0 => Off,
        0x100C.. => Charging(None),
        _ => On(Some(along(&[(3300, 0), (3648, 5), (3700, 20), (3750, 40), (3800, 55), (3850, 70), (3975, 100)], volts))),
    })
}

fn alpha_link(data: &[u8]) -> Option<Answer> {
    let [0x21, 0xbb, 0x03, link, ..] = *data else { return None };
    Some(if link == 1 { Off } else { Next })
}

fn alpha_charging(data: &[u8]) -> Option<Answer> {
    let [0x21, 0xbb, 0x0c, charging, ..] = *data else { return None };
    Some(if charging == 1 { Charging(None) } else { Next })
}

fn alpha(data: &[u8]) -> Option<Answer> {
    let [0x21, 0xbb, 0x0b, battery, ..] = *data else { return None };
    Some(On(Some(battery.min(100))))
}

fn alpha_2_link(data: &[u8]) -> Option<Answer> {
    let [0x53, 0x01, link, ..] = *data else { return None };
    Some(if link == 0 { Off } else { Next })
}

fn alpha_2(data: &[u8]) -> Option<Answer> {
    let [0x51, 0x02, battery @ 0..=100, ..] = *data else { return None };
    Some(On(Some(battery)))
}

fn cloud_3_link(data: &[u8]) -> Option<Answer> {
    let [0x0c, _, _, 1, _, 0x02, link, ..] = *data else { return None };
    Some(if link == 2 { Next } else { Off })
}

fn cloud_3(data: &[u8]) -> Option<Answer> {
    let [0x0c, _, _, 1, _, 0x06, battery, ..] = *data else { return None };
    Some(if battery > 100 { Off } else { On(Some(battery)) })
}

fn corsair_void(data: &[u8]) -> Option<Answer> {
    let [0x64, _, battery, _, link, ..] = *data else { return None };
    // The highest bit says that the microphone is up.
    Some(if link == 0 { Off } else { On(Some((battery & 0x7F).min(100))) })
}

fn corsair(data: &[u8]) -> Option<Answer> {
    match *data {
        [1, 1, 2, 0, low, high, ..] => {
            let level = u16::from_le_bytes([low, high]);
            (10..=1000).contains(&level).then_some(On(Some((level / 10) as u8)))
        }
        [1, 1, 2, 5, ..] => Some(Off),
        _ => None,
    }
}

fn corsair_awake(data: &[u8]) -> Option<Answer> {
    data.starts_with(&[1, 1, 2]).then_some(Next)
}

fn inzone(data: &[u8]) -> Option<Answer> {
    let [2, _, 4, 0xFF, _, 0, 0x96, 0xC3, _, 4, 0x10 | 0x20 | 0xA0, _, _, _, battery, ..] = *data else { return None };
    match battery {
        0xFF => Some(Off),
        0..=100 => Some(On(Some(battery))),
        _ => None,
    }
}

fn frame(head: &[u8], payload: &[u8]) -> Vec<u8> {
    [head, &[payload.len() as u8 + 1, 0], payload].concat()
}

fn payload<'a>(head: &[u8], data: &'a [u8]) -> Option<&'a [u8]> {
    let rest = data.strip_prefix(head)?;
    let length = *rest.first()? as usize;
    rest.get(2..length + 1)
}

/// With the newer ones of Logitech the question goes through a bridge in the receiver to the headset.
/// Where a feature lives depends on the model, so that is asked first.
fn centurion_battery(receiver: &Channel, head: &[u8]) -> Result<Option<Answer>> {
    let bridge = receiver.exchange(&frame(head, &[0, 1, 0, 3]), |data| match *payload(head, data)? {
        [0, 1, index, ..] => Some(index),
        _ => None,
    })?;
    let Some(bridge) = bridge.filter(|index| *index != 0) else { return Ok(None) };
    let through = |feature: u8, params: &[u8]| {
        let inner = [&[0, feature, 1], params].concat();
        let question = [&[bridge, 0x11, 0, inner.len() as u8], &inner[..]].concat();
        receiver.exchange(&frame(head, &question), |data| bridged(payload(head, data)?, bridge, feature))
    };
    let index = match through(0, &[0x01, 0x04])? {
        Some(Some(index)) if index != 0 => index,
        Some(None) => return Ok(Some(Off)),
        _ => return Ok(None),
    };
    Ok(through(index, &[])?.and_then(|level| match level {
        None => Some(Off),
        Some(level) => (level <= 100).then_some(On(Some(level))),
    }))
}

/// The first byte of the answer; `Some(None)` without a headset.
fn bridged(reply: &[u8], bridge: u8, feature: u8) -> Option<Option<u8>> {
    match *reply {
        [0xFF, from, 0x11, ..] if from == bridge => Some(None),
        [from, 0, _, 0, ..] if from == bridge => Some(None),
        [from, 0x10, _, _, 0, of, _, first, ..] if from == bridge && of == feature => Some(Some(first)),
        _ => None,
    }
}

pub(crate) struct File(HANDLE);
unsafe impl Send for File {}
unsafe impl Sync for File {}
impl Drop for File {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Watches for as long as it is kept.
pub struct Watch {
    over: Arc<AtomicBool>,
    wake: Arc<File>,
}
impl Watch {
    pub(crate) fn new() -> Result<Watch> {
        Ok(Watch { over: Default::default(), wake: Arc::new(File(unsafe { CreateEventW(None, true, false, None) }?)) })
    }
    /// What tells a thread that it is over.
    pub(crate) fn ends(&self) -> (Arc<AtomicBool>, Arc<File>) {
        (self.over.clone(), self.wake.clone())
    }
}
impl File {
    pub(crate) fn wait(&self, d: Duration) {
        unsafe { WaitForMultipleObjects(&[self.0], false, d.as_millis() as u32) };
    }
}
/// Whether this file knows how to ask it.
pub(crate) fn is_one(path: &str) -> bool {
    MODELS.iter().any(|m| m.vendor == LOGITECH && Model { interface: None, ..*m }.is_at(path))
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.over.store(true, SeqCst);
        let _ = unsafe { SetEvent(self.wake.0) };
    }
}
/// Reports every change; `None` while there is no headset that can be asked.
pub fn watch(post: Post<Option<State>>) -> Result<Watch> {
    let w = Watch::new()?;
    let (over, wake) = w.ends();
    thread("headset", move || {
        let mut last = Some(None);
        let mut tell = |s: Option<State>| {
            if last.as_ref() != Some(&s) {
                last = Some(s.clone());
                post(s);
            }
        };
        while !over.load(SeqCst) {
            let found = find();
            let mut heard = false;
            if let Some((model, receiver)) = &found {
                // An error means that it was unplugged.
                let _ = listen(model, receiver, &wake, &mut |s| {
                    heard = true;
                    tell(Some(s));
                });
            }
            if over.load(SeqCst) {
                return;
            }
            if !heard {
                tell(bluetooth());
            }
            wake.wait(LOOK);
        }
    });
    Ok(w)
}

/// A connected Bluetooth device that plays sound and tells its level.
fn bluetooth() -> Option<State> {
    let all = crate::net::paired();
    let mut told = all.into_iter().filter(|d| d.connected && d.battery.is_some()).peekable();
    told.peek()?;
    let sounds: Vec<String> = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::AudioRender).ok()?.join().ok()?.into_iter().filter_map(|d| Some(d.Name().ok()?.to_string())).collect();
    let d = told.find(|d| sounds.iter().any(|s| s.contains(&d.name)))?;
    Some(State { name: d.name, on: true, battery: d.battery, charging: false })
}

fn find() -> Option<(&'static Model, Channel)> {
    paths().iter().find_map(|path| {
        let model = MODELS.iter().find(|m| m.is_at(path))?;
        Some((model, Channel::open(path, model)?))
    })
}
/// Every HID channel that is there.
pub(crate) fn paths() -> Vec<String> {
    unsafe {
        let hid = HidD_GetHidGuid();
        let mut n = 0;
        let now = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &hid, PCWSTR::null(), now) != CR_SUCCESS {
            return vec![];
        }
        let mut list = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&hid, PCWSTR::null(), &mut list, now) != CR_SUCCESS {
            return vec![];
        }
        list.split(|c| *c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

impl Model {
    fn is_at(&self, path: &str) -> bool {
        let path = path.to_lowercase();
        // A device with one interface does not name it.
        let interface = self.interface.is_none_or(|n| path.contains(&format!("&mi_{n:02x}")) || (n == 0 && !path.contains("&mi_")));
        interface && self.products.iter().any(|p| path.contains(&format!("vid_{:04x}&pid_{p:04x}", self.vendor)))
    }
    fn suits(&self, caps: &HIDP_CAPS) -> bool {
        let long = self.vendor == LOGITECH && self.page.is_none();
        caps.OutputReportByteLength > 0 && (!long || caps.OutputReportByteLength == HIDPP) && self.page.is_none_or(|p| caps.UsagePage == p)
    }
    fn ask(&self, r: &Channel) -> Result<Option<Answer>> {
        match self.talk {
            Talk::Steps(steps) => r.steps(steps),
            Talk::CorsairV2 => {
                r.send(&[0, 2, 8, 2, 0x13])?;
                r.send(&[0, 2, 8, 2, 0x12])?;
                r.steps(&[(&[0, 2, 9, 2, 0x12], corsair_awake), (&[0, 2, 9, 2, 0x0f], corsair)])
            }
            Talk::Kingston => {
                let mut report = [0u8; 64];
                report[0] = 0x06;
                let _ = unsafe { HidD_GetInputReport(r.device.0, report.as_mut_ptr().cast(), report.len() as u32) };
                r.steps(&[(&[6, 0, 2, 0, 0x9A, 0, 0, 0x68, 0x4A, 0x8E, 0x0A, 0, 0, 0, 0xBB, 0x02], cloud_2_old)])
            }
            Talk::Centurion(head) => centurion_battery(r, head),
        }
    }
}

/// One way in and out of a device.
pub(crate) struct Channel {
    device: File,
    heard: File,
    sent: File,
    question: usize,
    answer: usize,
}
pub(crate) enum Heard {
    Report(Vec<u8>),
    /// Nobody watches any more.
    Over,
    Silence,
}

impl Channel {
    fn open(path: &str, model: &Model) -> Option<Channel> {
        Channel::with(path, |caps| model.suits(caps))
    }
    /// The channel for the long reports of Logitech.
    pub fn hidpp(path: &str) -> Option<Channel> {
        Channel::with(path, |caps| caps.UsagePage >= 0xff00 && caps.OutputReportByteLength == HIDPP)
    }
    /// The channel of a maker that is known by its page and by how long its reports are.
    pub fn of(path: &str, page: u16, answer: u16) -> Option<Channel> {
        Channel::with(path, |caps| caps.UsagePage == page && caps.InputReportByteLength == answer && caps.OutputReportByteLength > 0)
    }
    fn with(path: &str, suits: impl FnOnce(&HIDP_CAPS) -> bool) -> Option<Channel> {
        let open = |access| unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None).map(File) };
        // The wrong channels are left out before one is opened for reading.
        let caps = caps(&open(0).ok()?);
        if !suits(&caps) {
            return None;
        }
        let event = || unsafe { CreateEventW(None, true, false, None) }.map(File).ok();
        Some(Channel {
            device: open(GENERIC_READ.0 | GENERIC_WRITE.0).ok()?,
            heard: event()?,
            sent: event()?,
            question: caps.OutputReportByteLength as usize,
            answer: caps.InputReportByteLength as usize,
        })
    }
    /// Windows takes a question only in the full length the device announced.
    pub fn send(&self, question: &[u8]) -> Result<()> {
        let mut report = question.to_vec();
        report.resize(self.question, 0);
        unsafe {
            let mut o = OVERLAPPED { hEvent: self.sent.0, ..Default::default() };
            started(WriteFile(self.device.0, Some(&report), None, Some(&mut o)))?;
            if WaitForMultipleObjects(&[self.sent.0], false, PATIENCE.as_millis() as u32) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.device.0, Some(&o));
            }
            // Only after this may the report and `o` go.
            GetOverlappedResult(self.device.0, &o, &mut 0, true)
        }
    }
    /// The next report. `over` ends the waiting too.
    pub fn next(&self, over: Option<&File>, wait: Duration) -> Result<Heard> {
        let mut report = vec![0u8; self.answer.max(1)];
        unsafe {
            let mut o = OVERLAPPED { hEvent: self.heard.0, ..Default::default() };
            started(ReadFile(self.device.0, Some(&mut report), None, Some(&mut o)))?;
            let events: Vec<HANDLE> = [self.heard.0].into_iter().chain(over.map(|f| f.0)).collect();
            let woke = WaitForMultipleObjects(&events, false, wait.as_millis() as u32);
            if woke != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.device.0, Some(&o));
            }
            let mut n = 0;
            match GetOverlappedResult(self.device.0, &o, &mut n, true) {
                Ok(()) => {
                    report.truncate(n as usize);
                    // Windows puts a zero before reports without a number.
                    if report.first() == Some(&0) {
                        report.remove(0);
                    }
                    Ok(Heard::Report(report))
                }
                Err(e) if woke == WAIT_OBJECT_0 || e.code() != ERROR_OPERATION_ABORTED.to_hresult() => Err(e),
                Err(_) if woke == WAIT_TIMEOUT => Ok(Heard::Silence),
                Err(_) => Ok(Heard::Over),
            }
        }
    }
    /// Asks, and listens until an answer comes that `read` knows.
    fn exchange<T>(&self, question: &[u8], mut read: impl FnMut(&[u8]) -> Option<T>) -> Result<Option<T>> {
        self.send(question)?;
        let end = Instant::now() + PATIENCE;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Heard::Report(r) = self.next(None, left)? else { break };
            if let Some(a) = read(&r) {
                return Ok(Some(a));
            }
        }
        Ok(None)
    }
    fn steps(&self, steps: &[Step]) -> Result<Option<Answer>> {
        for (question, read) in steps {
            match self.exchange(question, read)? {
                Some(Next) => {}
                answer => return Ok(answer),
            }
        }
        Ok(None)
    }
    /// So that late answers do not pass for news.
    fn drain(&self) -> Result<()> {
        for _ in 0..32 {
            if !matches!(self.next(None, Duration::from_millis(50))?, Heard::Report(_)) {
                break;
            }
        }
        Ok(())
    }
}

/// Until the receiver is gone, or nobody watches any more.
fn listen(model: &Model, r: &Channel, over: &File, told: &mut dyn FnMut(State)) -> Result<()> {
    let mut known = false;
    let mut tell = |a: Option<Answer>| {
        let (on, battery, charging) = match a {
            Some(On(b)) => (true, b, false),
            Some(Charging(b)) => (true, b, true),
            // A receiver that never said anything is not shown; one that stopped has lost its headset.
            None if !known => return false,
            _ => (false, None, false),
        };
        known = true;
        told(State { name: model.name.into(), on, battery, charging });
        true
    };
    // The answer to a single question also comes by itself, and is not mixed up with another one.
    let direct = match model.talk {
        Talk::Steps([(_, read)]) => Some(*read),
        _ => None,
    };
    let calm = Duration::from_secs(if direct.is_some() { 1 } else { 10 });
    loop {
        if !tell(model.ask(r)?) {
            return Ok(());
        }
        r.drain()?;
        let asked = Instant::now();
        while let Some(left) = PAUSE.checked_sub(asked.elapsed()) {
            match r.next(Some(over), left)? {
                Heard::Report(report) => match direct.and_then(|read| read(&report)) {
                    Some(a) => {
                        tell(Some(a));
                    }
                    // Some other news: it may have been turned on or off, or put on its stand.
                    None if asked.elapsed() > calm => break,
                    None => {}
                },
                Heard::Over => return Ok(()),
                Heard::Silence => break,
            }
        }
    }
}

/// `ERROR_IO_PENDING` is no error: the work has begun.
fn started(r: Result<()>) -> Result<()> {
    r.or_else(|e| if e.code() == Error::from(ERROR_IO_PENDING).code() { Ok(()) } else { Err(e) })
}
fn caps(device: &File) -> HIDP_CAPS {
    let mut caps = HIDP_CAPS::default();
    unsafe {
        let mut data = PHIDP_PREPARSED_DATA::default();
        if HidD_GetPreparsedData(device.0, &mut data) {
            let _ = HidP_GetCaps(data, &mut caps);
            let _ = HidD_FreePreparsedData(data);
        }
    }
    caps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_receiver_belongs_to_one_model() {
        let mut all: Vec<_> = MODELS.iter().flat_map(|m| m.products.iter().map(|p| (m.vendor, *p))).collect();
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn the_right_channel_is_picked_from_its_path() {
        let nova = &MODELS[0];
        assert!(nova.is_at(r"\\?\HID#VID_1038&PID_2232&MI_03#8&1a2b&0&0000#{4d1e55b2}"));
        assert!(!nova.is_at(r"\\?\hid#vid_1038&pid_2232&mi_04#8&1a2b&0&0000#{4d1e55b2}"));
        assert!(!nova.is_at(r"\\?\hid#vid_046d&pid_2232&mi_03#8&1a2b&0&0000#{4d1e55b2}"));
        let arctis_9 = MODELS.iter().find(|m| m.name == "Arctis 9").unwrap();
        assert!(arctis_9.is_at(r"\\?\hid#vid_1038&pid_12c2#8&1a2b&0&0000#{4d1e55b2}"));
    }

    #[test]
    fn answers_are_read_byte_by_byte() {
        assert_eq!(nova_5(&[0xB0, 3, 0, 85, 0]), Some(On(Some(85))));
        assert_eq!(nova_5(&[0xB0, 2, 0, 0, 0]), Some(Off));
        assert_eq!(nova_5(&[0x45, 3, 0, 85]), None);
        assert_eq!(nova_5(&[0xB0]), None);
        assert_eq!(nova_7(&[0xB0, 0, 64, 3]), Some(On(Some(64))));
        assert_eq!(nova_7_steps(&[0xB0, 0, 3, 3]), Some(On(Some(75))));
        assert_eq!(arctis_9(&[0x20, 0, 0, 0x9A, 0]), Some(On(Some(100))));
        assert_eq!(gamebuds(&[0xB0, 0, 0, 3, 3, 90, 40]), Some(On(Some(40))));
        assert_eq!(gamebuds(&[0xB0, 0, 0, 1, 1, 90, 40]), Some(Off));
        assert_eq!(corsair_void(&[0x64, 0, 0x80 | 52, 0, 1]), Some(On(Some(52))));
        assert_eq!(corsair(&[1, 1, 2, 0, 0xEE, 0x02]), Some(On(Some(75))));
        assert_eq!(cloud_3(&[0x0c, 2, 3, 1, 0, 6, 77]), Some(On(Some(77))));
        assert_eq!(inzone(&[2, 14, 4, 0xFF, 12, 0, 0x96, 0xC3, 0x14, 4, 0x10, 2, 0, 0, 61, 0]), Some(On(Some(61))));
    }

    #[test]
    fn voltage_becomes_a_percentage() {
        assert_eq!(hidpp::<0x08, 0x0a>(&[0x11, 0xff, 0x08, 0x0a, 0x10, 0x04, 1]), Some(On(Some(100))));
        assert_eq!(hidpp::<0x08, 0x0a>(&[0x11, 0xff, 0x08, 0x0a, 0x0E, 0xD8, 1]), Some(On(Some(50))));
        assert_eq!(hidpp::<0x08, 0x0a>(&[0x11, 0xff, 0xff, 0x08, 0x0a, 5]), Some(Off));
        assert_eq!(hidpp::<0x08, 0x0a>(&[0x11, 0xff, 0x06, 0x0d, 0x10, 0x04]), None);
        assert_eq!(along(&[(3000, 0), (4000, 100)], 9000), 100);
    }

    #[test]
    fn sony_question_carries_its_sum() {
        let model = MODELS.iter().find(|m| m.vendor == SONY).unwrap();
        let Talk::Steps([(question, _)]) = model.talk else { panic!() };
        let sum = question[6..13].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        assert_eq!(question[13], sum);
    }

    #[test]
    fn bridge_answers_find_their_way_back() {
        let sent = frame(&[0x50, 0x23], &[5, 0x10, 0, 4, 0, 7, 1, 88]);
        let reply = payload(&[0x50, 0x23], &sent).unwrap();
        assert_eq!(bridged(reply, 5, 7), Some(Some(88)));
        assert_eq!(bridged(reply, 5, 6), None);
        assert_eq!(bridged(&[5, 0x11, 0, 0], 5, 7), None);
        assert_eq!(bridged(&[5, 0, 1, 0], 5, 7), Some(None));
        assert_eq!(payload(&[0x51], &[0x51, 60, 0, 1]), None);
    }

    #[test]
    fn the_dock_of_an_a50_says_that_it_charges() {
        let say = |charge, dock| [0x02, 0x0c, 6, 0, 0x06, 0x0c, charge, 0x4b, dock, 0];
        assert_eq!(a50(&say(71, 0)), Some(On(Some(71))));
        assert_eq!(a50(&say(71, 1)), Some(Charging(Some(71))));
        assert_eq!(a50(&say(0, 0)), Some(Off));
        assert_eq!(a50(&[0x02, 0x0c, 6, 0, 0x08, 0x0c, 71, 0, 0]), None);
    }

    /// What the headset of this PC answers.
    #[test]
    #[ignore]
    fn print_state() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let _w = watch(Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        }))
        .unwrap();
        println!("{:?}", rx.recv_timeout(Duration::from_secs(5)));
    }
}
