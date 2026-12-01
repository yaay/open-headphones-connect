//! Runs the whole session against a stand-in MOMENTUM 4 that answers the way the real ones in
//! protocol/sennheiser.rs's sources did, side effects included, then changes its settings and
//! checks what reached the headphones. No Bluetooth involved.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ohc_core::platform::{Bluetooth, Headset, Incoming, Link};
use ohc_core::protocol::gaia::{error, notification, pack, response, Reassembler, SENNHEISER};
use ohc_core::protocol::nothing::NcLevel;
use ohc_core::protocol::sennheiser::command;
use ohc_core::protocol::{Battery, Generation, NoiseMode, NoiseState, Switch, EQ_MANUAL};
use ohc_core::session::{self, Command, Phase, Snapshot};

/// What the stand-in headphones hold.
struct Held {
    model: &'static str,
    anc: bool,
    transparent: bool,
    /// Anti-wind, "comfort", adaptive: each a number and its value.
    modes: Vec<u8>,
    level: u8,
    /// Where the level was when transparent hearing came on.
    level_before: u8,
    gains: Vec<u8>,
    sound_mode: u8,
    /// By the command that reads each: 0 or 1.
    switches: Vec<(u16, u16, u8)>,
    power_off: u16,
    /// As a later firmware is said to: only one setting at a time.
    refuses_whole_list: bool,
    /// Every request that arrived, and those it did not know.
    heard: Vec<(u16, Vec<u8>)>,
    unknown: Vec<u16>,
}

impl Held {
    fn new() -> Held {
        Held {
            model: "M4AEBT Black",
            anc: true,
            transparent: false,
            modes: vec![1, 1, 2, 0, 3, 0],
            level: 30,
            level_before: 30,
            // Jazz.
            gains: vec![0xE0, 0x00, 0x16, 0x16, 0x00],
            sound_mode: 1,
            switches: vec![
                (command::GET_SMART_PAUSE, command::SET_SMART_PAUSE, 1),
                (command::GET_TOUCH_LOCK, command::SET_TOUCH_LOCK, 0),
                (command::GET_ON_HEAD_DETECTION, command::SET_ON_HEAD_DETECTION, 1),
                (command::GET_AUTO_ANSWER, command::SET_AUTO_ANSWER, 0),
                (command::GET_COMFORT_CALL, command::SET_COMFORT_CALL, 1),
                (command::GET_BASS_BOOST, command::SET_BASS_BOOST, 0),
            ],
            power_off: 900,
            refuses_whole_list: false,
            heard: Vec::new(),
            unknown: Vec::new(),
        }
    }

    /// The answer to a request (`Err` with the reason it is refused for) and what the headphones
    /// then announce unasked.
    fn take(&mut self, request: u16, p: &[u8]) -> (Result<Vec<u8>, u8>, Vec<(u16, Vec<u8>)>) {
        let mut announced = Vec::new();
        let answer = match request {
            command::GET_MODEL => Ok([self.model.as_bytes(), &[0]].concat()),
            command::GET_FIRMWARE => Ok(vec![0, 3, 0, 37, 0, 3]),
            command::GET_BATTERY => Ok(vec![70]),
            command::GET_CHARGING => Ok(vec![0, 0]),
            command::REGISTER => Ok(vec![]),
            command::GET_ANC => Ok(vec![u8::from(self.anc)]),
            command::SET_ANC => {
                self.anc = p[0] == 1;
                announced.push((command::GET_ANC, vec![p[0]]));
                if self.anc {
                    self.transparent = false;
                    self.level = 0;
                    announced.push((command::GET_ANC_LEVEL, vec![0]));
                    announced.push((command::GET_TRANSPARENT_HEARING, vec![0]));
                }
                Ok(vec![])
            }
            command::GET_ANC_MODES => Ok(self.modes.clone()),
            command::SET_ANC_MODES => {
                if p.len() == self.modes.len() && !self.refuses_whole_list {
                    self.modes = p.to_vec();
                } else if p.len() == 2 {
                    let at = self.modes.chunks(2).position(|pair| pair[0] == p[0]).unwrap();
                    self.modes[at * 2 + 1] = p[1];
                } else {
                    return (Err(5), announced);
                }
                // Even a write that changes nothing does this.
                self.transparent = false;
                self.level = 0;
                announced.push((command::GET_ANC_MODES, self.modes.clone()));
                Ok(vec![])
            }
            command::GET_ANC_LEVEL => Ok(vec![self.level]),
            command::SET_ANC_LEVEL => {
                self.level = p[0];
                announced.push((command::GET_ANC_LEVEL, vec![p[0]]));
                Ok(vec![])
            }
            command::GET_TRANSPARENT_HEARING => Ok(vec![u8::from(self.transparent)]),
            command::SET_TRANSPARENT_HEARING => {
                if p[0] == 1 && !self.transparent {
                    self.level_before = self.level;
                    self.level = 100;
                } else if p[0] == 0 && self.transparent {
                    self.level = self.level_before;
                }
                self.transparent = p[0] == 1;
                // The level first, a few milliseconds ahead.
                announced.push((command::GET_ANC_LEVEL, vec![self.level]));
                announced.push((command::GET_TRANSPARENT_HEARING, vec![p[0]]));
                Ok(vec![])
            }
            command::GET_EQ_CONFIG => Ok(vec![5, 0xC4, 0x3C, 0, 0]),
            // Asked without a byte, the real ones refuse.
            command::GET_EQ_GAINS if p.len() == 1 => Ok(self.gains.clone()),
            command::SET_EQ_BAND => {
                self.gains[usize::from(p[0])] = p[1];
                announced.push((command::EQ_CURVE, self.gains.clone()));
                Ok(vec![])
            }
            command::GET_SOUND_MODE => Ok(vec![0, self.sound_mode]),
            command::SET_SOUND_MODE => {
                self.sound_mode = p[1];
                announced.push((command::GET_SOUND_MODE, vec![0, p[1]]));
                Ok(vec![])
            }
            command::GET_AUTO_POWER_OFF if p == [0] => Ok([&[0], &self.power_off.to_be_bytes()[..]].concat()),
            command::SET_AUTO_POWER_OFF => {
                self.power_off = u16::from_be_bytes([p[1], p[2]]);
                Ok(vec![])
            }
            other => {
                if let Some(switch) = self.switches.iter_mut().find(|(get, set, _)| other == *get || other == *set) {
                    if other == switch.0 {
                        Ok(vec![switch.2])
                    } else {
                        switch.2 = p[0];
                        Ok(vec![])
                    }
                } else {
                    self.unknown.push(other);
                    Err(1)
                }
            }
        };
        (answer, announced)
    }

    fn switch(&self, get: u16) -> u8 {
        self.switches.iter().find(|(known, ..)| *known == get).unwrap().2
    }
}

type Listener = Box<dyn FnMut(Incoming) + Send>;

#[derive(Clone)]
struct Channel {
    held: Arc<Mutex<Held>>,
    reassembler: Arc<Mutex<Reassembler>>,
    listener: Arc<Mutex<Option<Listener>>>,
}

impl Channel {
    fn new(held: Held) -> Channel {
        Channel { held: Arc::new(Mutex::new(held)), reassembler: Arc::default(), listener: Arc::default() }
    }

    fn say(&self, command: u16, payload: &[u8]) {
        if let Some(listener) = self.listener.lock().unwrap().as_mut() {
            // In two pieces, as a serial channel may well deliver it.
            let bytes = pack(SENNHEISER, command, payload);
            let (first, second) = bytes.split_at(bytes.len() / 2);
            listener(Incoming::Bytes(first.to_vec()));
            listener(Incoming::Bytes(second.to_vec()));
        }
    }
}

impl Link for Channel {
    fn listen(&self, on_incoming: Listener) {
        *self.listener.lock().unwrap() = Some(on_incoming);
    }

    fn send(&self, bytes: &[u8]) -> Result<(), String> {
        for frame in self.reassembler.lock().unwrap().feed(bytes) {
            let (answer, announced) = {
                let mut held = self.held.lock().unwrap();
                held.heard.push((frame.command, frame.payload.clone()));
                held.take(frame.command, &frame.payload)
            };
            match answer {
                Ok(payload) => self.say(response(frame.command), &payload),
                Err(reason) => self.say(error(frame.command), &[reason]),
            }
            for (about, payload) in announced {
                self.say(notification(about), &payload);
            }
        }
        Ok(())
    }
}

struct Computer(Channel);

impl Bluetooth for Computer {
    fn radio_is_on(&self) -> bool {
        true
    }

    fn find_headset(&self) -> Option<Box<dyn Headset>> {
        Some(Box::new(Headphones(self.0.clone())))
    }
}

struct Headphones(Channel);

impl Headset for Headphones {
    fn name(&self) -> &str {
        "MOMENTUM 4"
    }

    fn is_connected(&self) -> bool {
        true
    }

    fn open(&self) -> Result<(Box<dyn Link>, Generation), String> {
        Ok((Box::new(self.0.clone()), Generation::Sennheiser))
    }

    fn connect_audio(&self) -> Result<(), String> {
        Ok(())
    }

    fn disconnect_audio(&self) -> Result<(), String> {
        Ok(())
    }
}

fn start(held: Held) -> (Arc<Mutex<Held>>, session::Handle, mpsc::Receiver<Snapshot>) {
    let channel = Channel::new(held);
    let held = channel.held.clone();
    let (seen, snapshots) = mpsc::channel::<Snapshot>();
    let session = session::spawn(Computer(channel), move |snapshot| {
        let _ = seen.send(snapshot.clone());
    });
    (held, session, snapshots)
}

fn wait_for(snapshots: &mpsc::Receiver<Snapshot>, last: &mut Snapshot, done: impl Fn(&Snapshot) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(last) {
        let left = deadline.saturating_duration_since(Instant::now());
        *last = snapshots.recv_timeout(left).unwrap_or_else(|_| panic!("the session got no further than {last:?}"));
    }
}

/// The snapshot shows a change at once and the headphones take it a moment later.
fn until(held: &Arc<Mutex<Held>>, done: impl Fn(&Held) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(&held.lock().unwrap()) {
        assert!(Instant::now() < deadline, "the headphones never got there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn noise(mode: NoiseMode) -> Command {
    Command::SetNoise(NoiseState { mode, ambient_level: 0, focus_on_voice: false })
}

fn mode(snapshot: &Snapshot) -> Option<NoiseMode> {
    snapshot.noise.map(|noise| noise.mode)
}

#[test]
fn stand_in_momentum_4_connects_reports_and_takes_settings() {
    let (held, session, snapshots) = start(Held::new());
    let mut last = Snapshot::default();
    wait_for(&snapshots, &mut last, |s| {
        s.phase == Phase::Connected && s.eq.is_some() && s.switches.len() == 7 && s.auto_power_off.is_some()
    });
    assert_eq!(last.model.as_deref(), Some("MOMENTUM 4"));
    assert_eq!(last.colour, Some(1), "M4AEBT Black");
    assert_eq!(last.firmware.as_deref(), Some("3.37.3"));
    assert_eq!(last.connections, 1);
    assert_eq!(last.battery.single, Some(Battery { level: 70, charging: false }));
    assert_eq!(mode(&last), Some(NoiseMode::NoiseCancelling));
    assert_eq!(last.noise_modes, [NoiseMode::NoiseCancelling, NoiseMode::Ambient, NoiseMode::Off]);
    assert_eq!((last.nc_level, last.nc_levels.as_slice()), (Some(NcLevel::High), &NcLevel::ALL[..]));
    let eq = last.eq.clone().unwrap();
    assert_eq!((eq.preset, eq.bands.as_slice(), eq.range, eq.clear_bass), (7, &[-3, 0, 2, 2, 0][..], 6, None));
    assert_eq!(last.eq_preset_names[7], "Jazz");
    assert_eq!(last.eq_frequencies, [63, 250, 1000, 4000, 8000]);
    assert_eq!(last.switch(Switch::PauseWhenRemoved), Some(true));
    // The headphones' own setting is a lock.
    assert_eq!(last.switch(Switch::TouchPanel), Some(true));
    assert_eq!(last.switch(Switch::AutoAnswer), Some(false));
    assert_eq!(last.switch(Switch::Podcast), Some(false));
    assert_eq!((last.auto_power_off, last.auto_power_off_options.len()), (Some(0x04), 4));
    assert_eq!(held.lock().unwrap().heard[0], (command::GET_MODEL, vec![]));

    // Transparent hearing puts the level at 100; leaving it, the headphones put it back.
    session.send(noise(NoiseMode::Ambient));
    wait_for(&snapshots, &mut last, |s| mode(s) == Some(NoiseMode::Ambient));
    until(&held, |h| h.anc && h.transparent && h.level == 100);
    session.send(noise(NoiseMode::NoiseCancelling));
    wait_for(&snapshots, &mut last, |s| mode(s) == Some(NoiseMode::NoiseCancelling) && s.nc_level == Some(NcLevel::High));
    until(&held, |h| h.anc && !h.transparent && h.level == 30);

    // Adaptive is a setting among three, written as the whole list with the others untouched.
    session.send(Command::SetNcLevel(NcLevel::Adaptive));
    wait_for(&snapshots, &mut last, |s| s.nc_level == Some(NcLevel::Adaptive));
    until(&held, |h| h.modes == [1, 1, 2, 0, 3, 1]);
    // Out of it, the write puts the level at 0, and the strength asked for follows.
    session.send(Command::SetNcLevel(NcLevel::Low));
    wait_for(&snapshots, &mut last, |s| s.nc_level == Some(NcLevel::Low));
    until(&held, |h| h.modes == [1, 1, 2, 0, 3, 0] && h.level == 100 && h.anc && !h.transparent);

    // Off and on again: turning noise cancelling on puts the level at 0, so it is put back.
    session.send(noise(NoiseMode::Off));
    wait_for(&snapshots, &mut last, |s| mode(s) == Some(NoiseMode::Off));
    until(&held, |h| !h.anc);
    session.send(noise(NoiseMode::NoiseCancelling));
    wait_for(&snapshots, &mut last, |s| mode(s) == Some(NoiseMode::NoiseCancelling));
    until(&held, |h| h.anc && h.level == 100);
    // From transparent hearing to off leaves it first, so the level is not left at its 100.
    session.send(Command::SetNcLevel(NcLevel::Mid));
    session.send(noise(NoiseMode::Ambient));
    session.send(noise(NoiseMode::Off));
    wait_for(&snapshots, &mut last, |s| mode(s) == Some(NoiseMode::Off));
    until(&held, |h| !h.anc && !h.transparent && h.level == 50);
    // And from off straight to transparent hearing keeps it for afterwards.
    session.send(noise(NoiseMode::Ambient));
    until(&held, |h| h.anc && h.transparent && h.level_before == 50);

    // A preset is a curve, written band by band.
    session.send(Command::SetEqPreset(1));
    wait_for(&snapshots, &mut last, |s| s.eq.as_ref().is_some_and(|eq| eq.preset == 1 && eq.bands == [0, 2, 3, 2, -2]));
    until(&held, |h| h.gains == [0, 20, 25, 15, 0xEC] && h.sound_mode == 1);
    // One fader moved: the other bands keep their exact gains, halves included.
    session.send(Command::SetEqBands { clear_bass: None, bands: vec![0, 2, 3, 2, 4] });
    wait_for(&snapshots, &mut last, |s| s.eq.as_ref().is_some_and(|eq| eq.preset == EQ_MANUAL && eq.bands[4] == 4));
    until(&held, |h| h.gains == [0, 20, 25, 15, 40]);
    // Beyond the range the headphones gave, the end of it.
    session.send(Command::SetEqBands { clear_bass: None, bands: vec![12, 2, 3, 2, 4] });
    until(&held, |h| h.gains == [60, 20, 25, 15, 40]);

    session.send(Command::SetSwitch(Switch::TouchPanel, false));
    session.send(Command::SetSwitch(Switch::BassBoost, true));
    session.send(Command::SetSwitch(Switch::PauseWhenRemoved, false));
    session.send(Command::SetSwitch(Switch::Podcast, true));
    session.send(Command::SetAutoPowerOff(0x11));
    // Not a choice these headphones have, and a switch they do not: neither is sent.
    session.send(Command::SetAutoPowerOff(0x00));
    session.send(Command::SetSwitch(Switch::Multipoint, true));
    session.send(Command::PowerOff);
    wait_for(&snapshots, &mut last, |s| {
        s.switch(Switch::TouchPanel) == Some(false)
            && s.switch(Switch::BassBoost) == Some(true)
            && s.switch(Switch::PauseWhenRemoved) == Some(false)
            && s.switch(Switch::Podcast) == Some(true)
            && s.auto_power_off == Some(0x11)
    });
    until(&held, |h| {
        h.switch(command::GET_TOUCH_LOCK) == 1
            && h.switch(command::GET_BASS_BOOST) == 1
            && h.switch(command::GET_SMART_PAUSE) == 0
            && h.sound_mode == 2
            && h.power_off == 0
    });

    let held = held.lock().unwrap();
    assert_eq!(held.unknown, [], "only commands the headphones know were sent");
    assert!(held.heard.iter().all(|(id, _)| command::ALL.contains(id)));
}

#[test]
fn a_curve_that_is_kept_but_not_heard_reads_as_flat() {
    // Jazz held, the sound mode at neutral: what is heard is flat.
    let (held, session, snapshots) = start(Held { sound_mode: 0, ..Held::new() });
    let mut last = Snapshot::default();
    wait_for(&snapshots, &mut last, |s| s.phase == Phase::Connected && s.eq.is_some() && s.switch(Switch::Podcast).is_some());
    let eq = last.eq.clone().unwrap();
    assert_eq!((eq.preset, eq.bands.as_slice()), (0, &[0, 0, 0, 0, 0][..]));
    // One fader moved from there: the equalizer comes on with that curve, not with Jazz and a change.
    session.send(Command::SetEqBands { clear_bass: None, bands: vec![0, 0, 0, 0, 3] });
    until(&held, |h| h.gains == [0, 0, 0, 0, 30] && h.sound_mode == 1);
}

#[test]
fn falls_back_to_one_setting_at_a_time() {
    let (held, session, snapshots) = start(Held { refuses_whole_list: true, ..Held::new() });
    let mut last = Snapshot::default();
    wait_for(&snapshots, &mut last, |s| s.phase == Phase::Connected && s.nc_level.is_some());
    session.send(Command::SetNcLevel(NcLevel::Adaptive));
    wait_for(&snapshots, &mut last, |s| s.nc_level == Some(NcLevel::Adaptive));
    until(&held, |h| h.modes == [1, 1, 2, 0, 3, 1]);
    let writes: Vec<Vec<u8>> =
        held.lock().unwrap().heard.iter().filter(|(id, _)| *id == command::SET_ANC_MODES).map(|(_, p)| p.clone()).collect();
    assert_eq!(writes, [vec![1, 1, 2, 0, 3, 1], vec![3, 1]]);
}

#[test]
fn writes_nothing_to_headphones_that_are_not_a_momentum_4() {
    // A MOMENTUM 5 under a MOMENTUM 4's name: the same service, other commands.
    let (held, session, snapshots) = start(Held { model: "M5AEBT Black", ..Held::new() });
    session.send(noise(NoiseMode::Off));
    let deadline = Instant::now() + Duration::from_millis(2500);
    while let Ok(snapshot) = snapshots.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        assert_ne!(snapshot.phase, Phase::Connected);
    }
    let held = held.lock().unwrap();
    assert!(!held.heard.is_empty());
    assert!(held.heard.iter().all(|(id, _)| *id == command::GET_MODEL), "{:04X?}", held.heard);
}
