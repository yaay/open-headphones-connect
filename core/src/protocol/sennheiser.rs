//! Sennheiser's commands for the MOMENTUM 4, which travel in GAIA frames ([`super::gaia`]).
//!
//! Written from what these projects found on real headphones (MIT, the last Apache-2.0):
//! Ariazonaa/momentum-control, whose published captures from firmware 3.37.3 and 3.38.3 the
//! tests here are made of, agrmohit/momentum-menu, Zhengyang-Liu/m4-companion,
//! f3Y0/momentum4-control, arjun1194/momentum-control-macos and timmo001/omarchy-momentumctl.
//!
//! Other Sennheiser models offer the same service with other commands behind the same numbers,
//! and some numbers next to the ones used here switch the headphones off, reset them or erase
//! their pairings. So [`request`] makes frames only for the commands listed in [`command`], and
//! the session sends none before the headphones have said they are a MOMENTUM 4.

use super::gaia;
use super::nothing::NcLevel;

pub const SERVICE_UUID: u128 = 0xA2129FF3_081B_4C45_8AFE_469D9C4842EC;

/// What the headphones are called on the card and in the panel.
pub const MODEL_NAME: &str = "MOMENTUM 4";

/// Every command this app sends. A getter takes no payload unless one is given here, and must
/// get exactly that: given a byte it does not expect, a getter may act as a setter.
pub mod command {
    /// `[feature]`: has the headphones announce that feature's changes on this link.
    pub const REGISTER: u16 = 0x0007;
    pub const SET_ON_HEAD_DETECTION: u16 = 0x0400;
    pub const GET_ON_HEAD_DETECTION: u16 = 0x0401;
    /// `[0, seconds u16]`, and `GET` takes `[0]`: the number of the timer.
    pub const SET_AUTO_POWER_OFF: u16 = 0x0600;
    pub const GET_AUTO_POWER_OFF: u16 = 0x0601;
    pub const GET_CHARGING: u16 = 0x0602;
    pub const GET_BATTERY: u16 = 0x0603;
    /// `[0, mode]`: see [`super::SOUND_EQUALIZER`].
    pub const SET_SOUND_MODE: u16 = 0x0803;
    pub const GET_SOUND_MODE: u16 = 0x0804;
    pub const SET_AUTO_ANSWER: u16 = 0x080A;
    pub const GET_AUTO_ANSWER: u16 = 0x080B;
    pub const SET_SMART_PAUSE: u16 = 0x080C;
    pub const GET_SMART_PAUSE: u16 = 0x080D;
    pub const SET_COMFORT_CALL: u16 = 0x0814;
    pub const GET_COMFORT_CALL: u16 = 0x0815;
    pub const GET_EQ_CONFIG: u16 = 0x1000;
    /// `[band, gain]`. There is no command for the whole curve.
    pub const SET_EQ_BAND: u16 = 0x1001;
    /// What a change of the curve is announced under, with every band's gain: the number of the
    /// command that reads one band, which is never sent.
    pub const EQ_CURVE: u16 = 0x1002;
    /// Takes one byte, whichever: asked with none it is refused.
    pub const GET_EQ_GAINS: u16 = 0x1003;
    pub const SET_BASS_BOOST: u16 = 0x1008;
    pub const GET_BASS_BOOST: u16 = 0x1009;
    pub const GET_FIRMWARE: u16 = 0x1201;
    pub const GET_MODEL: u16 = 0x1206;
    /// 1 is locked: the touch surface off.
    pub const SET_TOUCH_LOCK: u16 = 0x1606;
    pub const GET_TOUCH_LOCK: u16 = 0x1607;
    pub const SET_TRANSPARENT_HEARING: u16 = 0x1804;
    pub const GET_TRANSPARENT_HEARING: u16 = 0x1805;
    /// See [`super::Modes`].
    pub const SET_ANC_MODES: u16 = 0x1A00;
    pub const GET_ANC_MODES: u16 = 0x1A01;
    /// `[0…100]`, 0 the strongest noise cancelling.
    pub const SET_ANC_LEVEL: u16 = 0x1A02;
    pub const GET_ANC_LEVEL: u16 = 0x1A03;
    pub const SET_ANC: u16 = 0x1A04;
    pub const GET_ANC: u16 = 0x1A05;

    pub const ALL: [u16; 32] = [
        REGISTER,
        SET_ON_HEAD_DETECTION,
        GET_ON_HEAD_DETECTION,
        SET_AUTO_POWER_OFF,
        GET_AUTO_POWER_OFF,
        GET_CHARGING,
        GET_BATTERY,
        SET_SOUND_MODE,
        GET_SOUND_MODE,
        SET_AUTO_ANSWER,
        GET_AUTO_ANSWER,
        SET_SMART_PAUSE,
        GET_SMART_PAUSE,
        SET_COMFORT_CALL,
        GET_COMFORT_CALL,
        GET_EQ_CONFIG,
        SET_EQ_BAND,
        GET_EQ_GAINS,
        SET_BASS_BOOST,
        GET_BASS_BOOST,
        GET_FIRMWARE,
        GET_MODEL,
        SET_TOUCH_LOCK,
        GET_TOUCH_LOCK,
        SET_TRANSPARENT_HEARING,
        GET_TRANSPARENT_HEARING,
        SET_ANC_MODES,
        GET_ANC_MODES,
        SET_ANC_LEVEL,
        GET_ANC_LEVEL,
        SET_ANC,
        GET_ANC,
    ];
}

/// The features whose changes the headphones are asked to announce: battery, noise cancelling,
/// equalizer, transparent hearing, touch lock.
pub const FEATURES: [u8; 5] = [3, 13, 8, 12, 11];

/// The frame for a command, or `None` for one that is not among [`command::ALL`].
pub fn request(command: u16, payload: &[u8]) -> Option<Vec<u8>> {
    command::ALL.contains(&command).then(|| gaia::pack(gaia::SENNHEISER, command, payload))
}

/// What the headphones call themselves: `M4AEBT Black`, the model and the finish.
pub fn model_id(payload: &[u8]) -> String {
    let text = payload.split(|&b| b == 0).next().unwrap_or_default();
    String::from_utf8_lossy(text).trim().to_string()
}

pub fn is_momentum_4(model_id: &str) -> bool {
    model_id.split(' ').next() == Some("M4AEBT")
}

/// The number the app's pictures of a black pair go by.
pub const BLACK: u8 = 1;

/// The finish in what the headphones call themselves. Black is the only one a recording shows;
/// the others are `None` until their names are known, and keep the model's own colour.
pub fn colour(model_id: &str) -> Option<u8> {
    model_id.split(' ').nth(1).is_some_and(|finish| finish.eq_ignore_ascii_case("black")).then_some(BLACK)
}

/// Three numbers of two bytes each: `3.37.3`.
pub fn firmware(payload: &[u8]) -> Option<String> {
    let part = |at: usize| Some(u16::from_be_bytes([*payload.get(at)?, *payload.get(at + 1)?]));
    Some(format!("{}.{}.{}", part(0)?, part(2)?, part(4)?))
}

/// Noise cancelling's settings as the headphones list them: pairs of a setting's number and
/// its value. Read by number, since models differ in the order.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Modes(Vec<(u8, u8)>);

impl Modes {
    /// 0: the strength is the level the wearer set. 1: the headphones choose it.
    pub const ADAPTIVE: u8 = 3;

    pub fn parse(payload: &[u8]) -> Option<Modes> {
        (!payload.is_empty() && payload.len() % 2 == 0)
            .then(|| Modes(payload.chunks(2).map(|pair| (pair[0], pair[1])).collect()))
    }

    pub fn get(&self, id: u8) -> Option<u8> {
        self.0.iter().find(|(known, _)| *known == id).map(|(_, value)| *value)
    }

    pub fn adaptive(&self) -> bool {
        self.get(Self::ADAPTIVE) == Some(1)
    }

    /// The whole list with one value changed, to write back. `None` when the headphones did
    /// not list that setting.
    pub fn with(&self, id: u8, value: u8) -> Option<Vec<u8>> {
        self.get(id)?;
        Some(self.0.iter().flat_map(|&(known, old)| [known, if known == id { value } else { old }]).collect())
    }
}

/// The level behind a strength, and the strength a level counts as.
pub fn level_of(strength: NcLevel) -> Option<u8> {
    match strength {
        NcLevel::High => Some(0),
        NcLevel::Mid => Some(50),
        NcLevel::Low => Some(100),
        NcLevel::Adaptive => None,
    }
}

pub fn strength_of(level: u8) -> NcLevel {
    match level {
        0..=33 => NcLevel::High,
        34..=66 => NcLevel::Mid,
        _ => NcLevel::Low,
    }
}

pub const STRENGTHS: [NcLevel; 4] = NcLevel::ALL;

/// What the sound goes through: nothing, the equalizer, the mode that makes speech clearer, or
/// a profile made by a hearing test in Sennheiser's app (which this app never chooses).
pub const SOUND_NEUTRAL: u8 = 0;
pub const SOUND_EQUALIZER: u8 = 1;
pub const SOUND_PODCAST: u8 = 2;

pub fn sound_mode(payload: &[u8]) -> Option<u8> {
    payload.get(1).copied()
}

/// The equalizer's layout: how many bands, and the range of a gain, in tenths of a decibel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EqConfig {
    pub bands: u8,
    pub min: i8,
    pub max: i8,
}

impl EqConfig {
    pub fn parse(payload: &[u8]) -> Option<EqConfig> {
        let &[bands, min, max, ..] = payload else { return None };
        let config = EqConfig { bands, min: min as i8, max: max as i8 };
        (bands > 0 && config.min < config.max).then_some(config)
    }
}

/// One gain for each band, in tenths of a decibel.
pub fn gains(payload: &[u8]) -> Vec<i8> {
    payload.iter().map(|&gain| gain as i8).collect()
}

/// The frequencies Sennheiser's app labels the five bands with. (Asked, the headphones give
/// 90, 325, 1500, 6500 and 6500 Hz: two bands the same.)
pub const BAND_LABELS: [u32; 5] = [63, 250, 1000, 4000, 8000];

/// The presets of Sennheiser's app, in tenths of a decibel. The headphones know nothing of
/// presets: they hold one curve, and a preset is in effect when the curve is exactly it.
pub const PRESETS: [(&str, [i8; 5]); 8] = [
    ("Neutral", [0, 0, 0, 0, 0]),
    ("Rock", [0, 20, 25, 15, -20]),
    ("Pop", [0, -25, 0, 25, 0]),
    ("Dance", [35, 20, -15, 15, 30]),
    ("Hip-Hop", [30, 15, -15, 0, -15]),
    ("Classical", [-20, -15, 0, 35, 40]),
    ("Movie", [0, 0, 20, 20, -20]),
    ("Jazz", [-32, 0, 22, 22, 0]),
];

pub fn preset_of(gains: &[i8]) -> Option<u8> {
    PRESETS.iter().position(|(_, curve)| curve == gains).map(|at| at as u8)
}

/// The automatic power-off choices, by the numbers interfaces already have labels for
/// (Sony's), and each one's seconds: after 15 minutes, 30, an hour, never. Sennheiser's app
/// offers these four, and no others were tried on real headphones.
pub const AUTO_POWER_OFF: [(u8, u16); 4] = [(0x04, 900), (0x01, 1800), (0x02, 3600), (0x11, 0)];

/// The choice in effect, from `[timer, seconds u16]`. `None` for a time that is not a choice.
pub fn auto_power_off(payload: &[u8]) -> Option<u8> {
    let &[_, high, low, ..] = payload else { return None };
    let seconds = u16::from_be_bytes([high, low]);
    AUTO_POWER_OFF.iter().find(|(_, known)| *known == seconds).map(|(choice, _)| *choice)
}

pub fn set_auto_power_off(choice: u8) -> Option<Vec<u8>> {
    let (_, seconds) = AUTO_POWER_OFF.iter().find(|(known, _)| *known == choice)?;
    Some([&[0], &seconds.to_be_bytes()[..]].concat())
}

/// Whether a Bluetooth device of this name is a MOMENTUM 4. Owners can rename theirs; what
/// settles it is the model the headphones give once the link is open.
pub fn is_sennheiser_name(name: &str) -> bool {
    name.to_ascii_uppercase().contains("MOMENTUM 4")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace().map(|byte| u8::from_str_radix(byte, 16).unwrap()).collect()
    }

    // Payloads as a MOMENTUM 4 on firmware 3.37.3 sent and took them, from the captures in
    // Ariazonaa/momentum-control (MIT).

    #[test]
    fn reads_who_the_headphones_are() {
        let id = model_id(&hex("4D 34 41 45 42 54 20 42 6C 61 63 6B 00"));
        assert_eq!(id, "M4AEBT Black");
        assert!(is_momentum_4(&id));
        assert_eq!((colour(&id), colour("M4AEBT White"), colour("M4AEBT")), (Some(BLACK), None, None));
        // The MOMENTUM 5 and the ACCENTUM offer the same service and other commands.
        assert!(!is_momentum_4("M5AEBT Black"));
        assert!(!is_momentum_4("ACAEBT SE"));
        assert!(!is_momentum_4(""));
        assert_eq!(firmware(&hex("00 03 00 25 00 03")).as_deref(), Some("3.37.3"));
        assert_eq!(firmware(&hex("00 03 00")), None);
    }

    #[test]
    fn reads_and_writes_the_noise_cancelling_settings() {
        // Anti-wind at its maximum, the strength set by the wearer.
        let modes = Modes::parse(&hex("01 01 02 00 03 00")).unwrap();
        assert!(!modes.adaptive());
        assert_eq!(modes.with(Modes::ADAPTIVE, 1), Some(hex("01 01 02 00 03 01")));
        // A MOMENTUM 5 lists them in another order.
        assert!(Modes::parse(&hex("01 00 03 01 02 00")).unwrap().adaptive());
        assert_eq!(Modes::parse(&hex("01 00")).unwrap().with(Modes::ADAPTIVE, 1), None);
        assert_eq!(Modes::parse(&hex("01")), None);
        assert_eq!(Modes::parse(&[]), None);
    }

    #[test]
    fn maps_strengths_onto_the_level() {
        for strength in [NcLevel::High, NcLevel::Mid, NcLevel::Low] {
            assert_eq!(strength_of(level_of(strength).unwrap()), strength);
        }
        assert_eq!(level_of(NcLevel::Adaptive), None);
        assert_eq!(strength_of(30), NcLevel::High);
    }

    #[test]
    fn reads_the_equalizer() {
        let config = EqConfig::parse(&hex("05 C4 3C 00 00")).unwrap();
        assert_eq!(config, EqConfig { bands: 5, min: -60, max: 60 });
        assert_eq!(EqConfig::parse(&hex("05")), None);
        assert_eq!(gains(&hex("3C 3C 16 16 00")), [60, 60, 22, 22, 0]);
        assert_eq!(preset_of(&gains(&hex("E0 00 16 16 00"))), Some(7));
        assert_eq!(preset_of(&[60, 60, 22, 22, 0]), None);
        assert_eq!(sound_mode(&hex("00 02")), Some(SOUND_PODCAST));
        assert_eq!(sound_mode(&[]), None);
    }

    #[test]
    fn reads_and_writes_the_power_off_time() {
        assert_eq!(auto_power_off(&hex("00 03 84")), Some(0x04));
        assert_eq!(auto_power_off(&hex("00 00 00")), Some(0x11));
        assert_eq!(auto_power_off(&hex("00 00 3C")), None);
        assert_eq!(set_auto_power_off(0x01), Some(hex("00 07 08")));
        assert_eq!(set_auto_power_off(0x11), Some(hex("00 00 00")));
        // Sony's "after 5 minutes", which these headphones do not have.
        assert_eq!(set_auto_power_off(0x00), None);
    }

    #[test]
    fn makes_frames_only_for_the_commands_it_knows() {
        assert_eq!(request(command::GET_BATTERY, &[]), Some(hex("FF 03 00 00 04 95 06 03")));
        assert_eq!(request(command::SET_EQ_BAND, &[4, 10]), Some(hex("FF 03 00 02 04 95 10 01 04 0A")));

        // Factory reset, firmware update, power off, off the air until switched off and on,
        // restart, disconnecting and forgetting paired devices, the touch gestures, low latency,
        // sidetone (untried on these headphones), renaming, the audio-priority switches.
        let never = [
            0x0040, 0x0200, 0x0201, 0x0605, 0x0607, 0x060A, 0x060F, 0x0613, 0x1403, 0x1405, 0x1406, 0x1600,
            0x1604, 0x0817, 0x0805, 0x2801, 0x0405, 0x0407,
        ];
        for id in never {
            assert_eq!(request(id, &[]), None, "{id:04X}");
        }
        for id in command::ALL {
            assert!(!never.contains(&id), "{id:04X}");
            // In the power group only these four are known to be harmless.
            assert!(id >> 8 != 0x06 || (0x0600..=0x0603).contains(&id), "{id:04X}");
            // And nothing is sent as a response or a notification.
            assert_eq!(id & 0x0180, 0, "{id:04X}");
        }
    }

    #[test]
    fn knows_the_headphones_by_name() {
        assert!(is_sennheiser_name("MOMENTUM 4"));
        assert!(is_sennheiser_name("LE-Momentum 4"));
        assert!(!is_sennheiser_name("MOMENTUM TW 4"));
        assert!(!is_sennheiser_name("WH-1000XM4"));
    }
}
