//! Offers to pair headphones that are in pairing mode nearby and not yet
//! paired with this PC: the card appears with a Pair button. The Windows
//! counterpart of `macos/app/Pairing.swift`.
//!
//! Headphones in pairing mode say so over Bluetooth LE, for phones and PCs to
//! offer exactly this: Google Fast Pair (service data FE2C holding a
//! three-byte model id) and Microsoft Swift Pair (manufacturer data 0006 03 …,
//! with the name and often the classic address). Listening for those is cheap
//! and touches no audio. Pairing itself is classic Bluetooth, with a device
//! that a search found: an advertisement is anybody's word, so what it says
//! only ever leads to an offer. The device paired with has to answer the
//! search itself, as an audio device, under a supported headphone's name.
//!
//! `--probe-pairing` in a debug build prints what this hears and finds.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ohc_core::models;
use serde::Serialize;
use windows::core::{IInspectable, Ref, Result};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher, BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothMajorClass};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCustomPairing, DeviceInformationUpdate, DevicePairingKinds,
    DevicePairingRequestedEventArgs, DevicePairingResultStatus,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, IBuffer};

use crate::session::{self, Command, Phase, Snapshot};

/// The advertisement section that carries data for a 16-bit service id.
const SERVICE_DATA: u8 = 0x16;
/// The section that carries the sender's name in full, as against 0x08, a
/// shortened one.
const COMPLETE_NAME: u8 = 0x09;
const MICROSOFT: u16 = 0x0006;
/// How long headphones may go unheard before their offer is withdrawn: they
/// left pairing mode, or were paired with something else.
const HEARD_FOR: Duration = Duration::from_secs(30);

/// Fast Pair model ids, for advertisements that do not name their sender.
/// The WH-1000XM3's was heard from one; other Sony headphones name themselves.
const FAST_PAIR_MODELS: [(u32, &str); 1] = [(0x0BC95C, "WH-1000XM3")];

// ----- what an advertisement says -------------------------------------------

/// The name headphones go by in classic Bluetooth, which is the one people
/// know: over Bluetooth LE, Sony's call themselves "LE_WH-1000XM3".
pub fn classic_name(name: &str) -> &str {
    let trimmed = name.trim();
    trimmed.strip_prefix("LE_").unwrap_or(trimmed)
}

fn key(name: &str) -> String {
    classic_name(name).to_ascii_lowercase()
}

fn same(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

fn supported(name: &str) -> bool {
    models::generation_from_name(classic_name(name)).is_some()
}

/// The model id in a service-data section (the bytes after its type), where
/// it is Fast Pair's and the sender is in pairing mode. Three bytes are a
/// model id, sent only then; anything longer is an account filter.
pub fn fast_pair_model(section: &[u8]) -> Option<u32> {
    match section {
        [0x2C, 0xFE, a, b, c] => Some(u32::from_be_bytes([0, *a, *b, *c])),
        _ => None,
    }
}

/// What a Swift Pair beacon says (Microsoft's manufacturer data, after the
/// company id): the classic address where it gives one, and the name to show.
///
/// 03, a scenario, a reserved byte; then for scenario 1 the classic address
/// and the class of device, for 2 the class alone; then the name.
pub fn swift_pair(data: &[u8]) -> Option<(Option<u64>, Option<String>)> {
    if data.len() < 3 || data[0] != 0x03 {
        return None;
    }
    let (address, name_at) = match data[1] {
        0x01 => (
            data.get(3..9).map(|a| u64::from_le_bytes([a[0], a[1], a[2], a[3], a[4], a[5], 0, 0])),
            12,
        ),
        0x02 => (None, 6),
        _ => (None, 3),
    };
    let name = data
        .get(name_at..)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(|name| name.trim_matches(char::from(0)).trim().to_owned())
        .filter(|name| !name.is_empty());
    Some((address, name))
}

/// Something in pairing mode, as one advertisement told it.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub name: Option<String>,
    /// The classic Bluetooth address, where the advertisement gave it.
    pub address: Option<u64>,
    /// For the log: which of the two announcements it was.
    pub how: String,
}

fn bytes(buffer: &IBuffer) -> Option<Vec<u8>> {
    let mut read = vec![0u8; buffer.Length().ok()? as usize];
    if !read.is_empty() {
        DataReader::FromBuffer(buffer).ok()?.ReadBytes(&mut read).ok()?;
    }
    Some(read)
}

/// Names heard so far, by the sender's address. Windows hands over a name and
/// the pairing announcement as two advertisements where a Mac joins them.
type Names = Mutex<HashMap<u64, String>>;

/// The name behind a Fast Pair model id the app knows.
pub fn fast_pair_name(model: u32) -> Option<&'static str> {
    FAST_PAIR_MODELS.iter().find(|(id, _)| *id == model).map(|(_, name)| *name)
}

fn read(args: &BluetoothLEAdvertisementReceivedEventArgs, names: &Names) -> Option<Said> {
    let sender = args.BluetoothAddress().ok()?;
    let advertisement = args.Advertisement().ok()?;
    let sections = advertisement.DataSections().ok()?;
    let mut names = names.lock().ok()?;

    let mut model = None;
    for section in &sections {
        let Some(data) = section.Data().ok().and_then(|data| bytes(&data)) else { continue };
        match section.DataType().ok() {
            // Only a name sent in full is one to go by. A WH-1000XM3 in
            // pairing mode sends a shortened one, "WH", beside its model id.
            Some(COMPLETE_NAME) => {
                if let Ok(name) = String::from_utf8(data) {
                    if names.len() > 512 {
                        names.clear();
                    }
                    names.insert(sender, name);
                }
            }
            Some(SERVICE_DATA) => model = model.or(fast_pair_model(&data)),
            _ => {}
        }
    }

    let mut said = Said { name: None, address: None, how: String::new() };
    let mut pairable = false;
    if let Some(model) = model {
        pairable = true;
        said.how = format!("Fast Pair {model:06x}");
        said.name = fast_pair_name(model).map(str::to_owned);
    }
    said.name = said.name.or_else(|| names.get(&sender).cloned());
    if let Ok(makers) = advertisement.ManufacturerData() {
        for maker in &makers {
            if maker.CompanyId().ok() != Some(MICROSOFT) {
                continue;
            }
            let Some((address, name)) = maker.Data().ok().and_then(|data| bytes(&data)).and_then(|data| swift_pair(&data))
            else {
                continue;
            };
            pairable = true;
            said.how = if said.how.is_empty() { "Swift Pair".into() } else { format!("{}, Swift Pair", said.how) };
            said.address = address;
            if name.is_some() {
                said.name = name;
            }
        }
    }
    pairable.then_some(said)
}

fn listen(on_heard: impl Fn(Said) + Send + 'static) -> Result<BluetoothLEAdvertisementWatcher> {
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    // Active, so that names sent only in answer to a scan are heard too.
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    let names = Names::default();
    watcher.Received(&TypedEventHandler::new(
        move |_, args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            if let Some(said) = args.as_ref().and_then(|args| read(args, &names)) {
                on_heard(said);
            }
            Ok(())
        },
    ))?;
    watcher.Start()?;
    Ok(watcher)
}

// ----- what Windows knows about a device ------------------------------------

fn paired_names() -> Vec<String> {
    let list = || -> Result<Vec<String>> {
        let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
        let paired = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()?;
        Ok((&paired).into_iter().filter_map(|info| info.Name().ok()).map(|name| name.to_string()).collect())
    };
    list().unwrap_or_default()
}

fn is_paired(name: &str, address: Option<u64>) -> bool {
    if let Some(address) = address {
        let known = BluetoothDevice::FromBluetoothAddressAsync(address)
            .and_then(|found| found.get())
            .and_then(|device| device.DeviceInformation())
            .and_then(|info| info.Pairing())
            .and_then(|pairing| pairing.IsPaired());
        if let Ok(paired) = known {
            return paired;
        }
    }
    // Without an address: headphones of this name are paired already, so
    // these are those, in pairing mode for something else.
    paired_names().iter().any(|paired| same(paired, name))
}

/// A classic device that a search turned up.
struct Found {
    info: DeviceInformation,
    name: String,
    address: u64,
    audio: bool,
}

fn describe(info: DeviceInformation) -> Option<Found> {
    let device = BluetoothDevice::FromIdAsync(&info.Id().ok()?).and_then(|device| device.get()).ok()?;
    Some(Found {
        name: info.Name().map(|name| name.to_string()).unwrap_or_default(),
        address: device.BluetoothAddress().unwrap_or(0),
        audio: device
            .ClassOfDevice()
            .and_then(|class| class.MajorClass())
            .is_ok_and(|major| major == BluetoothMajorClass::AudioVideo),
        info,
    })
}

enum Seen {
    Device(DeviceInformation),
    /// A device found earlier has more to say, its name as a rule.
    More(DeviceInformationUpdate),
    /// Windows has looked everywhere once; it goes on reporting newcomers.
    LookedAround,
}

/// Searches for classic devices that are not paired with this PC, for up to
/// `seconds`. `each` gets every device as it turns up, again when its name
/// becomes known, and `None` about once a second; it returns true to stop.
/// Windows takes half a minute to look around, so stopping early matters.
fn search(seconds: u64, mut each: impl FnMut(Option<Found>) -> bool) {
    let mut look = || -> Result<()> {
        let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(false)?;
        let watcher = DeviceInformation::CreateWatcherAqsFilter(&selector)?;
        let (tx, rx) = mpsc::channel();
        let (added, updated, done) = (tx.clone(), tx.clone(), tx);
        watcher.Added(&TypedEventHandler::new(move |_, info: Ref<DeviceInformation>| {
            if let Some(info) = info.as_ref() {
                let _ = added.send(Seen::Device(info.clone()));
            }
            Ok(())
        }))?;
        watcher.Updated(&TypedEventHandler::new(move |_, update: Ref<DeviceInformationUpdate>| {
            if let Some(update) = update.as_ref() {
                let _ = updated.send(Seen::More(update.clone()));
            }
            Ok(())
        }))?;
        // A watcher wants this one listened to as well, or it reports nothing.
        watcher.Removed(&TypedEventHandler::new(|_, _: Ref<DeviceInformationUpdate>| Ok(())))?;
        watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _: Ref<IInspectable>| {
            let _ = done.send(Seen::LookedAround);
            Ok(())
        }))?;
        watcher.Start()?;

        let deadline = Instant::now() + Duration::from_secs(seconds);
        let mut known: HashMap<String, DeviceInformation> = HashMap::new();
        while Instant::now() < deadline {
            let found = match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Seen::Device(info)) => {
                    known.insert(info.Id()?.to_string(), info.clone());
                    describe(info)
                }
                Ok(Seen::More(update)) => match known.get(&update.Id()?.to_string()) {
                    Some(info) => {
                        info.Update(&update)?;
                        describe(info.clone())
                    }
                    None => None,
                },
                Ok(Seen::LookedAround) | Err(_) => None,
            };
            if each(found) {
                break;
            }
        }
        watcher.Stop()
    };
    if let Err(e) = look() {
        crate::log!("Pairing: the search failed: {}", e.message());
    }
}

/// Pairs with `info`. Headphones have nothing to show a number on, so only a
/// pairing that needs no code goes through: nothing is ever confirmed, or
/// typed, on the user's behalf.
fn pair_with(info: &DeviceInformation) -> std::result::Result<(), String> {
    let asked_for_a_code = Arc::new(AtomicBool::new(false));
    let pair = || -> Result<DevicePairingResultStatus> {
        let pairing = info.Pairing()?;
        if pairing.IsPaired()? {
            return Ok(DevicePairingResultStatus::AlreadyPaired);
        }
        let custom = pairing.Custom()?;
        let asked = asked_for_a_code.clone();
        let token = custom.PairingRequested(&TypedEventHandler::new(
            move |_: Ref<DeviceInformationCustomPairing>, args: Ref<DevicePairingRequestedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    if args.PairingKind()? == DevicePairingKinds::ConfirmOnly {
                        args.Accept()?;
                    } else {
                        asked.store(true, Ordering::Relaxed);
                    }
                }
                Ok(())
            },
        ))?;
        let result = custom.PairAsync(DevicePairingKinds::ConfirmOnly)?.get();
        let _ = custom.RemovePairingRequested(token);
        result?.Status()
    };
    match pair() {
        Ok(DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired) => Ok(()),
        _ if asked_for_a_code.load(Ordering::Relaxed) => {
            Err("These asked for a code, which headphones don't. Pair them in Bluetooth settings instead.".into())
        }
        Ok(status) => {
            Err(format!("Pairing didn't work (result {}). Put them in pairing mode again and retry.", status.0))
        }
        Err(e) => Err(format!("Pairing didn't work ({}). Put them in pairing mode again and retry.", e.message())),
    }
}

// ----- the offer -------------------------------------------------------------

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Offered,
    /// Finding the headphones, pairing, then waiting for them to connect.
    Working,
    Failed,
}

/// The offer as the card shows it.
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// What the headphones call themselves.
    pub name: String,
    pub stage: Stage,
    /// What is going on while working, or what went wrong.
    pub message: Option<String>,
}

struct Offer {
    name: String,
    address: Option<u64>,
    stage: Stage,
    message: Option<String>,
    last_heard: Instant,
    /// Made up, for trying the card without headphones (`--offer NAME`).
    preview: bool,
}

impl Offer {
    fn view(&self) -> View {
        View { name: self.name.clone(), stage: self.stage, message: self.message.clone() }
    }
}

#[derive(Default)]
struct State {
    offer: Option<Offer>,
    /// Headphones the user said "not now" to, until the app is started again.
    declined: HashSet<String>,
}

enum Msg {
    Heard(Said),
    Pair,
    Wanted(bool),
    Preview(String),
}

/// What the offers need from the rest of the app.
pub struct Hooks {
    /// The offer changed: what to show now, or `None` when nothing is on
    /// offer any more. `fresh` for a new offer, which brings the card up.
    pub changed: Box<dyn Fn(Option<View>, bool) + Send>,
    pub session: session::Handle,
    pub snapshot: Box<dyn Fn() -> Snapshot + Send>,
}

/// The app's handle on the offers. The listening and the pairing happen on a
/// thread of their own.
pub struct Pairing {
    tx: Sender<Msg>,
    state: Arc<Mutex<State>>,
}

impl Pairing {
    /// Starts the thread, and the listening if `wanted`.
    pub fn start(wanted: bool, hooks: Hooks) -> Pairing {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(State::default()));
        let worker = Worker {
            rx,
            tx: tx.clone(),
            state: state.clone(),
            hooks,
            watcher: None,
            busy: Arc::new(AtomicBool::new(false)),
            logged: HashSet::new(),
            passed_over: HashMap::new(),
        };
        thread::Builder::new()
            .name("pairing-offers".into())
            .spawn(move || worker.run(wanted))
            .expect("failed to start the pairing thread");
        Pairing { tx, state }
    }

    pub fn view(&self) -> Option<View> {
        self.state.lock().unwrap().offer.as_ref().map(Offer::view)
    }

    /// The user pressed Pair, or Try again.
    pub fn pair_now(&self) {
        let _ = self.tx.send(Msg::Pair);
    }

    /// The user closed the offer: these headphones are not offered again
    /// until the app is started again.
    pub fn not_now(&self) {
        let mut state = self.state.lock().unwrap();
        if let Some(offer) = state.offer.take() {
            state.declined.insert(key(&offer.name));
        }
    }

    pub fn set_wanted(&self, wanted: bool) {
        let _ = self.tx.send(Msg::Wanted(wanted));
    }

    pub fn preview(&self, name: String) {
        let _ = self.tx.send(Msg::Preview(name));
    }
}

struct Worker {
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    state: Arc<Mutex<State>>,
    hooks: Hooks,
    watcher: Option<BluetoothLEAdvertisementWatcher>,
    /// Set while a pairing is under way, when what is heard is not wanted.
    busy: Arc<AtomicBool>,
    logged: HashSet<String>,
    /// Names that were heard and passed over, and when: asking Windows whether
    /// headphones are paired is too slow to do for every advertisement.
    passed_over: HashMap<String, Instant>,
}

impl Worker {
    /// What was heard and how pairing went, in the log, each thing once.
    fn log(&mut self, what: String) {
        if self.logged.len() > 200 {
            self.logged.clear();
        }
        if self.logged.insert(what.clone()) {
            crate::log!("Pairing: {what}");
        }
    }

    fn run(mut self, wanted: bool) {
        crate::bluetooth::init_thread();
        self.set_listening(wanted);
        loop {
            match self.rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Msg::Heard(said)) => self.heard(said),
                Ok(Msg::Pair) => self.pair(),
                Ok(Msg::Wanted(wanted)) => {
                    self.set_listening(wanted);
                    if !wanted {
                        self.withdraw();
                    }
                }
                Ok(Msg::Preview(name)) => self.offer(name, None, true),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn set_listening(&mut self, wanted: bool) {
        match (wanted, self.watcher.take()) {
            (true, Some(watcher)) => self.watcher = Some(watcher),
            (true, None) => {
                let (tx, busy) = (self.tx.clone(), self.busy.clone());
                let started = listen(move |said| {
                    if !busy.load(Ordering::Relaxed) {
                        let _ = tx.send(Msg::Heard(said));
                    }
                });
                match started {
                    Ok(watcher) => self.watcher = Some(watcher),
                    Err(e) => self.log(format!("could not listen for headphones in pairing mode: {}", e.message())),
                }
            }
            (false, Some(watcher)) => {
                let _ = watcher.Stop();
            }
            (false, None) => {}
        }
    }

    /// Headphones that left pairing mode, or were paired with something
    /// else, are no longer on offer.
    fn tick(&mut self) {
        let gone = self.state.lock().unwrap().offer.as_ref().is_some_and(|offer| {
            offer.stage == Stage::Offered && !offer.preview && offer.last_heard.elapsed() > HEARD_FOR
        });
        if gone {
            self.withdraw();
        }
    }

    fn withdraw(&mut self) {
        if self.state.lock().unwrap().offer.take().is_some() {
            (self.hooks.changed)(None, false);
        }
    }

    fn offer(&mut self, name: String, address: Option<u64>, preview: bool) {
        let offer =
            Offer { name, address, stage: Stage::Offered, message: None, last_heard: Instant::now(), preview };
        let view = offer.view();
        self.state.lock().unwrap().offer = Some(offer);
        (self.hooks.changed)(Some(view), true);
    }

    fn heard(&mut self, said: Said) {
        // An advertisement that names nothing is passed over: finding out what
        // sent it would take a search, which makes Bluetooth audio stutter.
        let Some(name) = said.name.as_deref().map(classic_name).map(str::to_owned) else { return };
        let id = key(&name);
        {
            let mut state = self.state.lock().unwrap();
            if let Some(offer) = state.offer.as_mut() {
                // One offer at a time; hearing its headphones again keeps it.
                if same(&offer.name, &name) && !offer.preview {
                    offer.last_heard = Instant::now();
                    offer.address = offer.address.or(said.address);
                }
                return;
            }
            if state.declined.contains(&id) {
                return;
            }
        }
        if self.passed_over.get(&id).is_some_and(|at| at.elapsed() < HEARD_FOR) {
            return;
        }
        if !supported(&name) {
            self.passed_over.insert(id, Instant::now());
            // Not by name, which may be what somebody nearby calls their own.
            return self.log(format!("heard something that is not supported headphones in pairing mode ({})", said.how));
        }
        self.log(format!("heard {name} in pairing mode ({})", said.how));
        if is_paired(&name, said.address) {
            self.passed_over.insert(id, Instant::now());
            return self.log(format!("{name} is paired with this PC already"));
        }
        self.log(format!("offering to pair {name}"));
        self.offer(name, said.address, false);
    }

    fn set_stage(&mut self, stage: Stage, message: Option<&str>) -> bool {
        let view = {
            let mut state = self.state.lock().unwrap();
            // Closed meanwhile: the user turned it down.
            let Some(offer) = state.offer.as_mut() else { return false };
            offer.stage = stage;
            offer.message = message.map(str::to_owned);
            offer.last_heard = Instant::now();
            offer.view()
        };
        (self.hooks.changed)(Some(view), false);
        true
    }

    fn fail(&mut self, why: &str) {
        self.log(format!("failed: {why}"));
        self.set_stage(Stage::Failed, Some(why));
    }

    fn pair(&mut self) {
        let Some((name, address, preview)) =
            self.state.lock().unwrap().offer.as_ref().map(|o| (o.name.clone(), o.address, o.preview))
        else {
            return;
        };
        self.busy.store(true, Ordering::Relaxed);
        self.find_and_pair(&name, address, preview);
        self.busy.store(false, Ordering::Relaxed);
    }

    fn find_and_pair(&mut self, name: &str, address: Option<u64>, preview: bool) {
        if !self.set_stage(Stage::Working, Some("Looking for them…")) {
            return;
        }
        if preview {
            thread::sleep(Duration::from_secs(4));
            return self.withdraw();
        }

        // With a device a search found, even where the advertisement gave an
        // address: see the top. The search goes on until it finds them or
        // time is up.
        let mut theirs = None;
        let mut turned_down = false;
        let mut seen = Vec::new();
        let state = self.state.clone();
        search(45, |found| {
            let Some(device) = found else {
                // Closed meanwhile: the user turned the offer down.
                turned_down = state.lock().unwrap().offer.is_none();
                return turned_down;
            };
            // The log names only supported headphones: whatever else is
            // nearby is other people's, and none of its business.
            seen.push(format!(
                "the search found {}, audio: {}",
                if supported(&device.name) {
                    &device.name
                } else if device.name.is_empty() {
                    "an unnamed device"
                } else {
                    "another device"
                },
                device.audio
            ));
            // Only what says it is an audio device, under the name on offer,
            // and under the advertisement's address where it gave one.
            let wanted = device.audio
                && supported(&device.name)
                && same(&device.name, name)
                && address.is_none_or(|said| said == device.address);
            if wanted {
                theirs = Some(device.info);
            }
            wanted
        });
        for line in seen {
            self.log(line);
        }
        if turned_down {
            return;
        }
        let Some(info) = theirs else {
            return self.fail("Couldn't find them. Check that they are still in pairing mode.");
        };

        if !self.set_stage(Stage::Working, Some("Pairing…")) {
            return;
        }
        self.log(format!("pairing with {name}"));
        if let Err(why) = pair_with(&info) {
            return self.fail(&why);
        }

        // Paired: Windows connects them by itself as a rule. The session is
        // told to look again, and asked to connect them if it finds them idle.
        self.set_stage(Stage::Working, Some("Connecting…"));
        for second in 0..40 {
            thread::sleep(Duration::from_secs(1));
            let snapshot = (self.hooks.snapshot)();
            let theirs = snapshot.device_name.as_deref().is_some_and(|theirs| same(theirs, name));
            if theirs && snapshot.phase == Phase::Connected {
                self.log(format!("{name} is paired and connected"));
                // The card goes on as the connect card.
                return self.withdraw();
            }
            self.hooks.session.send(Command::Rescan);
            if theirs && snapshot.phase == Phase::Disconnected && second % 10 == 5 {
                self.hooks.session.send(Command::Connect);
            }
        }
        self.fail("Paired, but they haven't connected. Use Connect in the panel.");
    }
}

// ----- the probe -------------------------------------------------------------

/// Prints what the app would hear and find: every announcement of pairing
/// mode for `seconds`, then the classic devices one search turns up.
pub fn probe(seconds: u64) {
    crate::bluetooth::init_thread();
    println!("Listening for {seconds} s for headphones in pairing mode…");
    let heard = Arc::new(Mutex::new(HashSet::new()));
    let seen = heard.clone();
    let watcher = listen(move |said| {
        let line = format!(
            "  {} in pairing mode ({}){}",
            said.name.as_deref().unwrap_or("something unnamed"),
            said.how,
            said.address.map(|a| format!(", classic address {a:012x}")).unwrap_or_default()
        );
        if seen.lock().unwrap().insert(line.clone()) {
            println!("{line}");
        }
    });
    match watcher {
        Ok(watcher) => {
            thread::sleep(Duration::from_secs(seconds));
            let _ = watcher.Stop();
            if heard.lock().unwrap().is_empty() {
                println!("  nothing announced pairing mode");
            }
        }
        Err(e) => println!("  could not listen: {}", e.message()),
    }

    println!("Paired with this PC already: {}", paired_names().join(", "));
    println!("Searching for {seconds} s for classic devices that are not paired…");
    let started = Instant::now();
    let mut count = 0;
    search(seconds, |found| {
        if let Some(device) = found {
            count += 1;
            println!(
                "  after {:.1} s: {} [{:012x}], audio: {}, supported: {}",
                started.elapsed().as_secs_f32(),
                if device.name.is_empty() { "an unnamed device" } else { &device.name },
                device.address,
                device.audio,
                supported(&device.name)
            );
        }
        false
    });
    println!("  {count} reports in all");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_names_over_bluetooth_le_lose_their_prefix() {
        assert_eq!(classic_name("LE_WH-1000XM3"), "WH-1000XM3");
        assert_eq!(classic_name("  WH-1000XM5 "), "WH-1000XM5");
        assert!(same("LE_WH-1000XM3", "wh-1000xm3"));
        assert!(!same("WH-1000XM3", "WH-1000XM4"));
        assert!(supported("LE_WH-1000XM3"));
        assert!(!supported("Somebody's speaker"));
    }

    #[test]
    fn three_bytes_of_fast_pair_data_mean_pairing_mode() {
        // What a WH-1000XM3 in pairing mode sends.
        assert_eq!(fast_pair_model(&[0x2C, 0xFE, 0x0B, 0xC9, 0x5C]), Some(0x0BC95C));
        // An account filter, sent when not in pairing mode.
        assert_eq!(fast_pair_model(&[0x2C, 0xFE, 0x00, 0x40, 0x11, 0x22, 0x33, 0x44]), None);
        // Some other service's data.
        assert_eq!(fast_pair_model(&[0x0F, 0x18, 0x64, 0x00, 0x00]), None);
        assert_eq!(fast_pair_model(&[]), None);
        // A real WH-1000XM3 names itself only "WH" beside this id, so the
        // id has to be enough to know it by.
        assert_eq!(fast_pair_name(0x0BC95C), Some("WH-1000XM3"));
        assert!(supported(fast_pair_name(0x0BC95C).unwrap()));
        assert_eq!(fast_pair_name(0x123456), None);
    }

    #[test]
    fn swift_pair_gives_a_name_and_sometimes_an_address() {
        // Pairing over classic Bluetooth: address, class of device, name.
        let mut classic = vec![0x03, 0x01, 0x80, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x04, 0x04, 0x24];
        classic.extend_from_slice(b"WH-1000XM5");
        assert_eq!(swift_pair(&classic), Some((Some(0x112233445566), Some("WH-1000XM5".into()))));
        // Bluetooth LE with classic: class of device, name.
        let mut both = vec![0x03, 0x02, 0x80, 0x04, 0x04, 0x24];
        both.extend_from_slice(b"LinkBuds S");
        assert_eq!(swift_pair(&both), Some((None, Some("LinkBuds S".into()))));
        // Bluetooth LE only, and no name.
        assert_eq!(swift_pair(&[0x03, 0x00, 0x80]), Some((None, None)));
        // Microsoft's other beacons are not Swift Pair.
        assert_eq!(swift_pair(&[0x01, 0x09, 0x20, 0x02]), None);
        // Cut short: still pairing mode, with nothing to go by.
        assert_eq!(swift_pair(&[0x03, 0x01, 0x80, 0x66]), Some((None, None)));
    }
}
