//! A live link to a Sennheiser MOMENTUM 4: what `serve` is for Sony's headsets. The rest of
//! the session (finding the device, telling a fresh connection from a hiccup, the snapshot, the
//! commands) is shared.
//!
//! Noise control is three things in these headphones: noise cancelling on or off, a level that
//! is either theirs to choose ("adaptive") or the wearer's, and transparent hearing, which only
//! works while noise cancelling is on. The panel's three modes are made of them:
//!
//! | mode             | noise cancelling | transparent hearing |
//! |------------------|------------------|---------------------|
//! | off              | off              | either              |
//! | ambient sound    | on               | on                  |
//! | noise cancelling | on               | off                 |
//!
//! They also change each other. Turning noise cancelling on, or writing its settings, turns
//! transparent hearing off and puts the level at 0; transparent hearing puts it at 100 and,
//! turned off, back where it was. So every change here ends by reading all of it again.

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use super::{tracing, Batteries, Command, LinkError, LinkResult, Msg, Phase, Session, Snapshot, REFRESH_EVERY};
use crate::platform::{Incoming, Link};
use crate::protocol::gaia::{self, Frame, Kind};
use crate::protocol::nothing::NcLevel;
use crate::protocol::sennheiser::{self, command, EqConfig, Modes, PRESETS};
use crate::protocol::{Battery, EqState, NoiseMode, NoiseState, Switch, EQ_MANUAL};

/// The headphones answer within 40 ms. One question at a time: the next waits for the answer.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1500);

/// The on/off settings that are one command to read and one to write, each with a byte that is
/// 0 or 1. The touch panel's byte is a lock: 1 is off.
const SWITCHES: [(Switch, u16, u16); 6] = [
    (Switch::PauseWhenRemoved, command::GET_SMART_PAUSE, command::SET_SMART_PAUSE),
    (Switch::TouchPanel, command::GET_TOUCH_LOCK, command::SET_TOUCH_LOCK),
    (Switch::OnHeadDetection, command::GET_ON_HEAD_DETECTION, command::SET_ON_HEAD_DETECTION),
    (Switch::AutoAnswer, command::GET_AUTO_ANSWER, command::SET_AUTO_ANSWER),
    (Switch::ComfortCall, command::GET_COMFORT_CALL, command::SET_COMFORT_CALL),
    (Switch::BassBoost, command::GET_BASS_BOOST, command::SET_BASS_BOOST),
];

/// What came of a question.
enum Reply {
    Answer(Vec<u8>),
    /// The headphones would not, with their reason: 5 for a payload they do not take.
    Refused,
    Silence,
}

#[derive(Default)]
struct State {
    /// `None` until the headphones have said.
    anc: Option<bool>,
    transparent: bool,
    /// `None` until the headphones have listed their noise-cancelling settings.
    modes: Option<Modes>,
    level: u8,
    charging: bool,
    eq: Option<EqConfig>,
    /// The curve the headphones hold, in tenths of a decibel.
    gains: Vec<i8>,
    sound_mode: u8,
    /// While a curve is being written band by band, the headphones announce each step on the
    /// way: curves that are half the old one and half the new.
    writing_curve: bool,
}

impl State {
    fn adaptive(&self) -> bool {
        self.modes.as_ref().is_some_and(Modes::adaptive)
    }

    /// The curve that is heard: the one held, or with the sound mode at neutral a flat one,
    /// the held one being kept but left out.
    fn heard(&self) -> Vec<i8> {
        if self.sound_mode == sennheiser::SOUND_NEUTRAL {
            vec![0; self.gains.len()]
        } else {
            self.gains.clone()
        }
    }
}

struct SennheiserConn {
    link: Box<dyn Link>,
    id: u64,
    state: State,
}

/// Tenths of a decibel as the whole decibels the panel's faders go by.
fn whole(gain: i8) -> i8 {
    (f32::from(gain) / 10.0).round() as i8
}

impl Session {
    pub(super) fn serve_sennheiser(&mut self, link: Box<dyn Link>) -> String {
        self.next_link_id += 1;
        let id = self.next_link_id;
        let tx = self.tx.clone();
        let mut reassembler = gaia::Reassembler::default();
        link.listen(Box::new(move |incoming| match incoming {
            Incoming::Bytes(bytes) => {
                for frame in reassembler.feed(&bytes) {
                    let _ = tx.send(Msg::Gaia(id, frame));
                }
            }
            // Only Sony frames come whole.
            Incoming::Frame(_) => {}
            Incoming::Closed(why) => {
                let _ = tx.send(Msg::Closed(id, why));
            }
        }));

        let mut conn = SennheiserConn { link, id, state: State::default() };
        self.queue.clear();

        if let Err(e) = self.sennheiser_handshake(&mut conn) {
            return e.describe();
        }
        self.snap.model = Some(sennheiser::MODEL_NAME.into());
        self.snap.notice = None;
        if self.arrival.back(Instant::now()) {
            self.connections += 1;
            crate::log!("Headphones connected (connection {} since the app started)", self.connections);
        }
        self.set_phase(Phase::Connected);

        // The card can appear now; the settings fill in behind it.
        if let Err(e) = self.sennheiser_extras(&mut conn) {
            return e.describe();
        }
        self.publish();

        let mut last_refresh = Instant::now();
        loop {
            while let Some(command) = self.next_command() {
                match self.sennheiser_execute(&mut conn, command) {
                    Ok(true) => {}
                    Ok(false) => return "ended on request".into(),
                    Err(e) => return e.describe(),
                }
                self.publish();
            }
            // The headphones announce the battery, noise control and the equalizer themselves;
            // the on/off settings they never do, and another app may have changed one.
            if last_refresh.elapsed() > REFRESH_EVERY {
                last_refresh = Instant::now();
                let read = self
                    .sennheiser_read_battery(&mut conn)
                    .and_then(|()| self.sennheiser_read_noise(&mut conn))
                    .and_then(|()| self.sennheiser_read_settings(&mut conn));
                if let Err(e) = read {
                    return e.describe();
                }
            }
            if let Err(e) = self.sennheiser_pump(&mut conn, Duration::from_secs(1), true, None) {
                return e.describe();
            }
            if !self.device.as_ref().is_some_and(|d| d.is_connected()) {
                return "the headset disconnected".into();
            }
        }
    }

    /// Who the headphones are, then enough to show the battery and the noise mode. Nothing is
    /// written before they have said they are a MOMENTUM 4: other Sennheiser models offer the
    /// same service and mean other things by the same commands.
    fn sennheiser_handshake(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        let Reply::Answer(id) = self.sennheiser_ask(conn, command::GET_MODEL, &[])? else {
            return Err(LinkError::Closed("no answer from the headset".into()));
        };
        let id = sennheiser::model_id(&id);
        if !sennheiser::is_momentum_4(&id) {
            return Err(LinkError::Closed(format!("these headphones say they are \"{id}\", not a MOMENTUM 4")));
        }
        // Before the card appears, which shows the headphones in their colour.
        self.snap.colour = sennheiser::colour(&id);
        self.sennheiser_ask(conn, command::GET_FIRMWARE, &[])?;
        self.sennheiser_read_battery(conn)?;
        self.sennheiser_read_noise(conn)
    }

    fn sennheiser_extras(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        // From here on the headphones say when one of these changes. One that will not is still
        // read every minute.
        for feature in sennheiser::FEATURES {
            self.sennheiser_ask(conn, command::REGISTER, &[feature])?;
        }
        self.sennheiser_ask(conn, command::GET_EQ_CONFIG, &[])?;
        self.sennheiser_read_equalizer(conn)?;
        self.sennheiser_read_settings(conn)
    }

    fn sennheiser_read_battery(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        self.sennheiser_ask(conn, command::GET_CHARGING, &[])?;
        self.sennheiser_ask(conn, command::GET_BATTERY, &[])?;
        Ok(())
    }

    fn sennheiser_read_noise(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        for request in [
            command::GET_ANC,
            command::GET_ANC_MODES,
            command::GET_ANC_LEVEL,
            command::GET_TRANSPARENT_HEARING,
        ] {
            self.sennheiser_ask(conn, request, &[])?;
        }
        Ok(())
    }

    fn sennheiser_read_equalizer(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        self.sennheiser_ask(conn, command::GET_EQ_GAINS, &[0])?;
        self.sennheiser_ask(conn, command::GET_SOUND_MODE, &[])?;
        Ok(())
    }

    fn sennheiser_read_settings(&mut self, conn: &mut SennheiserConn) -> LinkResult<()> {
        for (_, get, _) in SWITCHES {
            self.sennheiser_ask(conn, get, &[])?;
        }
        self.sennheiser_ask(conn, command::GET_AUTO_POWER_OFF, &[0])?;
        Ok(())
    }

    /// Returns `Ok(false)` when the link should be closed afterwards.
    fn sennheiser_execute(&mut self, conn: &mut SennheiserConn, command: Command) -> LinkResult<bool> {
        match command {
            Command::SetNoise(state) if self.snap.noise_modes.contains(&state.mode) => {
                self.snap.noise = Some(NoiseState { mode: state.mode, ambient_level: 0, focus_on_voice: false });
                self.publish();
                match state.mode {
                    NoiseMode::Off => {
                        // Out of transparent hearing first, so that the level is back where it
                        // was when noise cancelling is next turned on.
                        if conn.state.anc == Some(true) && conn.state.transparent {
                            self.sennheiser_ask(conn, command::SET_TRANSPARENT_HEARING, &[0])?;
                        }
                        self.sennheiser_ask(conn, command::SET_ANC, &[0])?;
                    }
                    NoiseMode::Ambient => {
                        if conn.state.anc != Some(true) {
                            self.sennheiser_cancel(conn, None)?;
                        }
                        self.sennheiser_ask(conn, command::SET_TRANSPARENT_HEARING, &[1])?;
                    }
                    _ => self.sennheiser_cancel(conn, None)?,
                }
                self.sennheiser_read_noise(conn)?;
            }
            Command::SetNcLevel(strength) if self.snap.nc_levels.contains(&strength) => {
                self.snap.nc_level = Some(strength);
                self.snap.noise =
                    Some(NoiseState { mode: NoiseMode::NoiseCancelling, ambient_level: 0, focus_on_voice: false });
                self.publish();
                self.sennheiser_cancel(conn, Some(strength))?;
                self.sennheiser_read_noise(conn)?;
            }
            Command::SetEqPreset(preset) => {
                if let Some((_, curve)) = PRESETS.get(usize::from(preset)) {
                    self.sennheiser_write_curve(conn, curve.to_vec())?;
                }
            }
            Command::SetEqBands { bands, .. } => {
                // The panel deals in whole decibels. A band it left alone keeps its exact gain.
                let shown = self.snap.eq.as_ref().map(|eq| eq.bands.clone()).unwrap_or_default();
                let heard = conn.state.heard();
                if bands.len() == shown.len() && bands.len() == heard.len() {
                    let curve = (0..bands.len())
                        .map(|at| if bands[at] == shown[at] { heard[at] } else { bands[at].saturating_mul(10) })
                        .collect();
                    self.sennheiser_write_curve(conn, curve)?;
                }
            }
            Command::SetSwitch(Switch::Podcast, on) if self.snap.switch(Switch::Podcast).is_some() => {
                self.snap.set_switch(Switch::Podcast, on);
                self.publish();
                let mode = if on { sennheiser::SOUND_PODCAST } else { sennheiser::SOUND_EQUALIZER };
                self.sennheiser_ask(conn, command::SET_SOUND_MODE, &[0, mode])?;
                self.sennheiser_ask(conn, command::GET_SOUND_MODE, &[])?;
            }
            Command::SetSwitch(id, on) if self.snap.switch(id).is_some() => {
                if let Some((_, get, set)) = SWITCHES.into_iter().find(|(known, ..)| *known == id) {
                    self.snap.set_switch(id, on);
                    self.publish();
                    let byte = u8::from(on != (id == Switch::TouchPanel));
                    self.sennheiser_ask(conn, set, &[byte])?;
                    self.sennheiser_ask(conn, get, &[])?;
                }
            }
            Command::SetAutoPowerOff(choice) if self.snap.auto_power_off_options.contains(&choice) => {
                if let Some(payload) = sennheiser::set_auto_power_off(choice) {
                    self.snap.auto_power_off = Some(choice);
                    self.publish();
                    self.sennheiser_ask(conn, command::SET_AUTO_POWER_OFF, &payload)?;
                    self.sennheiser_ask(conn, command::GET_AUTO_POWER_OFF, &[0])?;
                }
            }
            Command::Disconnect => {
                self.disconnect_audio();
                return Ok(false);
            }
            // Not on these headphones, or not done by this app yet.
            _ => {}
        }
        Ok(true)
    }

    /// Into noise cancelling, at `strength` or, with `None`, as strong as it last was.
    fn sennheiser_cancel(&mut self, conn: &mut SennheiserConn, strength: Option<NcLevel>) -> LinkResult<()> {
        let adaptive = conn.state.adaptive();
        let want_adaptive = match strength {
            Some(NcLevel::Adaptive) => true,
            Some(_) => false,
            None => adaptive,
        };
        // The level to write at the end, where it is the wearer's to set.
        let mut level = strength.and_then(sennheiser::level_of);
        if conn.state.anc != Some(true) {
            // Off leaves the level alone, and on puts it at 0.
            level = level.or(Some(conn.state.level));
            self.sennheiser_ask(conn, command::SET_ANC, &[1])?;
        } else if conn.state.transparent {
            // The headphones put the level back where it was themselves.
            self.sennheiser_ask(conn, command::SET_TRANSPARENT_HEARING, &[0])?;
        } else if want_adaptive != adaptive {
            level = level.or(Some(conn.state.level));
        }
        if want_adaptive != adaptive {
            self.sennheiser_set_adaptive(conn, want_adaptive)?;
        }
        if let Some(level) = level.filter(|_| !want_adaptive) {
            self.sennheiser_ask(conn, command::SET_ANC_LEVEL, &[level])?;
        }
        Ok(())
    }

    /// Firmware 3.37.3 takes the whole list of settings with one changed, or the one setting by
    /// itself; a later one is said to take only the whole list. So that first, and the other if
    /// it is refused.
    fn sennheiser_set_adaptive(&mut self, conn: &mut SennheiserConn, on: bool) -> LinkResult<()> {
        let alone = vec![Modes::ADAPTIVE, u8::from(on)];
        let whole = conn.state.modes.as_ref().and_then(|modes| modes.with(Modes::ADAPTIVE, u8::from(on)));
        let first = whole.unwrap_or_else(|| alone.clone());
        if let Reply::Refused = self.sennheiser_ask(conn, command::SET_ANC_MODES, &first)? {
            if first != alone {
                self.sennheiser_ask(conn, command::SET_ANC_MODES, &alone)?;
            }
        }
        Ok(())
    }

    /// Has the headphones hold `curve` (tenths of a decibel) and play through it. There is no
    /// command for a whole curve: each band that differs is written by itself.
    fn sennheiser_write_curve(&mut self, conn: &mut SennheiserConn, curve: Vec<i8>) -> LinkResult<()> {
        let Some(config) = conn.state.eq else { return Ok(()) };
        let held = conn.state.gains.clone();
        if curve.len() != held.len() {
            return Ok(());
        }
        let curve: Vec<i8> = curve.into_iter().map(|gain| gain.clamp(config.min, config.max)).collect();
        if let Some(eq) = self.snap.eq.as_mut() {
            eq.preset = sennheiser::preset_of(&curve).unwrap_or(EQ_MANUAL);
            eq.bands = curve.iter().map(|&gain| whole(gain)).collect();
        }
        self.publish();

        conn.state.writing_curve = true;
        let mut written = Ok(());
        for (band, (&want, &have)) in curve.iter().zip(&held).enumerate() {
            if want != have {
                written = self.sennheiser_ask(conn, command::SET_EQ_BAND, &[band as u8, want as u8]).map(|_| ());
                if written.is_err() {
                    break;
                }
            }
        }
        conn.state.writing_curve = false;
        written?;
        if conn.state.sound_mode != sennheiser::SOUND_EQUALIZER {
            self.sennheiser_ask(conn, command::SET_SOUND_MODE, &[0, sennheiser::SOUND_EQUALIZER])?;
        }
        self.sennheiser_read_equalizer(conn)
    }

    /// Takes in one frame from the headphones: an answer, or a change they announce. An
    /// acknowledgement of a write is empty and says nothing; what was written is read back.
    fn on_sennheiser(&mut self, conn: &mut SennheiserConn, frame: Frame) {
        if tracing() {
            crate::log!("< {:04X} {:02x?}", frame.command, frame.payload);
        }
        if frame.vendor != gaia::SENNHEISER || !matches!(frame.kind(), Kind::Response | Kind::Notification) {
            return;
        }
        let payload = &frame.payload;
        let Some(&first) = payload.first() else { return };
        let state = &mut conn.state;
        match frame.about() {
            command::GET_BATTERY => {
                self.snap.battery =
                    Batteries { single: Some(Battery { level: first.min(100), charging: state.charging }), ..Batteries::default() };
            }
            command::GET_CHARGING => {
                state.charging = first == 1;
                if let Some(battery) = self.snap.battery.single.as_mut() {
                    battery.charging = state.charging;
                }
            }
            command::GET_FIRMWARE if frame.kind() == Kind::Response => {
                self.snap.firmware = sennheiser::firmware(payload);
            }
            command::GET_ANC => state.anc = Some(first == 1),
            command::GET_ANC_MODES => state.modes = Modes::parse(payload).or(state.modes.take()),
            command::GET_ANC_LEVEL => state.level = first.min(100),
            command::GET_TRANSPARENT_HEARING => state.transparent = first == 1,
            command::GET_EQ_CONFIG if frame.kind() == Kind::Response => state.eq = EqConfig::parse(payload),
            command::GET_EQ_GAINS if frame.kind() == Kind::Response => state.gains = sennheiser::gains(payload),
            command::EQ_CURVE if frame.kind() == Kind::Notification => {
                if state.writing_curve {
                    return;
                }
                state.gains = sennheiser::gains(payload);
            }
            command::GET_SOUND_MODE => {
                let Some(mode) = sennheiser::sound_mode(payload) else { return };
                state.sound_mode = mode;
                self.snap.set_switch(Switch::Podcast, mode == sennheiser::SOUND_PODCAST);
            }
            command::GET_AUTO_POWER_OFF if frame.kind() == Kind::Response => {
                self.snap.auto_power_off = sennheiser::auto_power_off(payload);
                self.snap.auto_power_off_options = sennheiser::AUTO_POWER_OFF.iter().map(|(choice, _)| *choice).collect();
            }
            about => {
                if let Some((id, ..)) = SWITCHES.into_iter().find(|(_, get, _)| *get == about) {
                    self.snap.set_switch(id, (first == 1) != (id == Switch::TouchPanel));
                }
                return;
            }
        }
        self.sennheiser_describe(conn);
    }

    /// Puts what the headphones said about noise control and the equalizer into the snapshot's
    /// terms.
    fn sennheiser_describe(&mut self, conn: &SennheiserConn) {
        let state = &conn.state;
        if let Some(anc) = state.anc {
            let mode = match (anc, state.transparent) {
                (false, _) => NoiseMode::Off,
                (true, true) => NoiseMode::Ambient,
                (true, false) => NoiseMode::NoiseCancelling,
            };
            self.snap.noise = Some(NoiseState { mode, ambient_level: 0, focus_on_voice: false });
            self.snap.noise_modes = vec![NoiseMode::NoiseCancelling, NoiseMode::Ambient, NoiseMode::Off];
        }
        if state.anc.is_some() && state.modes.is_some() {
            self.snap.nc_levels = sennheiser::STRENGTHS.to_vec();
            self.snap.nc_level =
                Some(if state.adaptive() { NcLevel::Adaptive } else { sennheiser::strength_of(state.level) });
        }

        let Some(config) = state.eq.filter(|config| usize::from(config.bands) == state.gains.len()) else { return };
        let heard = state.heard();
        self.snap.eq = Some(EqState {
            preset: sennheiser::preset_of(&heard).unwrap_or(EQ_MANUAL),
            clear_bass: None,
            bands: heard.iter().map(|&gain| whole(gain)).collect(),
            range: config.max / 10,
        });
        if heard.len() == sennheiser::BAND_LABELS.len() {
            self.snap.eq_presets = (0..PRESETS.len() as u8).collect();
            self.snap.eq_preset_names = PRESETS.iter().map(|(name, _)| (*name).to_string()).collect();
            self.snap.eq_frequencies = sennheiser::BAND_LABELS.to_vec();
        }
    }

    /// Sends a request and waits for what comes of it.
    fn sennheiser_ask(&mut self, conn: &mut SennheiserConn, request: u16, payload: &[u8]) -> LinkResult<Reply> {
        let Some(frame) = sennheiser::request(request, payload) else {
            crate::log!("Not sent: {request:04X} is not a command this app sends");
            return Ok(Reply::Silence);
        };
        if tracing() {
            crate::log!("> {request:04X} {payload:02x?}");
        }
        conn.link.send(&frame).map_err(LinkError::Closed)?;
        self.sennheiser_pump(conn, ANSWER_TIMEOUT, false, Some(request))
    }

    /// Takes in what arrives until the answer to `request` does (which it returns), or
    /// `timeout` passes, or, when `yield_on_command`, a command comes in.
    fn sennheiser_pump(
        &mut self,
        conn: &mut SennheiserConn,
        timeout: Duration,
        yield_on_command: bool,
        request: Option<u16>,
    ) -> LinkResult<Reply> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(Reply::Silence);
            }
            match self.rx.recv_timeout(left) {
                Ok(Msg::Gaia(id, frame)) if id == conn.id => {
                    let ours = frame.vendor == gaia::SENNHEISER && request == Some(frame.about());
                    let reply = match frame.kind() {
                        Kind::Response if ours => Some(Reply::Answer(frame.payload.clone())),
                        Kind::Error if ours => {
                            crate::log!("The headphones refused {:04X} ({:02x?})", frame.about(), frame.payload);
                            Some(Reply::Refused)
                        }
                        _ => None,
                    };
                    self.on_sennheiser(conn, frame);
                    if self.snap.phase == Phase::Connected {
                        self.publish();
                    }
                    if let Some(reply) = reply {
                        return Ok(reply);
                    }
                }
                Ok(Msg::Closed(id, why)) if id == conn.id => {
                    return Err(LinkError::Closed(why.unwrap_or_else(|| "the headset closed the link".into())));
                }
                Ok(Msg::Command(command)) => {
                    self.queue.push_back(command);
                    if yield_on_command {
                        return Ok(Reply::Silence);
                    }
                }
                Ok(_) => {} // left over from an earlier link
                Err(RecvTimeoutError::Timeout) => return Ok(Reply::Silence),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(LinkError::Closed("the app is shutting down".into()));
                }
            }
        }
    }
}

/// Made-up headphones for `--demo "MOMENTUM 4"`.
pub(super) fn demo_snapshot(name: &str, connections: u64) -> Snapshot {
    let mut snap = Snapshot {
        phase: Phase::Connected,
        device_name: Some(name.into()),
        model: Some(sennheiser::MODEL_NAME.into()),
        colour: Some(sennheiser::BLACK),
        battery: Batteries { single: Some(Battery { level: 80, charging: false }), ..Batteries::default() },
        noise: Some(NoiseState { mode: NoiseMode::NoiseCancelling, ambient_level: 0, focus_on_voice: false }),
        noise_modes: vec![NoiseMode::NoiseCancelling, NoiseMode::Ambient, NoiseMode::Off],
        nc_level: Some(NcLevel::Adaptive),
        nc_levels: sennheiser::STRENGTHS.to_vec(),
        eq: Some(EqState { preset: 0, clear_bass: None, bands: vec![0; 5], range: 6 }),
        eq_presets: (0..PRESETS.len() as u8).collect(),
        eq_preset_names: PRESETS.iter().map(|(name, _)| (*name).to_string()).collect(),
        eq_frequencies: sennheiser::BAND_LABELS.to_vec(),
        firmware: Some("demo".into()),
        auto_power_off: Some(0x04),
        auto_power_off_options: sennheiser::AUTO_POWER_OFF.iter().map(|(choice, _)| *choice).collect(),
        connections,
        ..Snapshot::default()
    };
    for (id, on) in [
        (Switch::PauseWhenRemoved, true),
        (Switch::TouchPanel, true),
        (Switch::OnHeadDetection, true),
        (Switch::AutoAnswer, false),
        (Switch::ComfortCall, true),
        (Switch::BassBoost, false),
        (Switch::Podcast, false),
    ] {
        snap.set_switch(id, on);
    }
    snap
}

/// The made-up headphones' faders after a preset is chosen.
pub(super) fn demo_curve(preset: u8) -> Option<Vec<i8>> {
    PRESETS.get(usize::from(preset)).map(|(_, curve)| curve.iter().map(|&gain| whole(gain)).collect())
}
