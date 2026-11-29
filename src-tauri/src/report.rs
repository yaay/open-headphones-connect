//! What the app knows about the headphones, as text for a problem report.
//!
//! It leaves out anything personal: the name the owner gave the headphones,
//! and the names and addresses of the devices they are paired with. The Mac
//! app's report has the same lines (`macos/app/Settings.swift`).

use std::ffi::c_void;

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

use crate::session::Snapshot;

/// A value's name as the interface knows it: `connected`, `noise_cancelling`.
fn word<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".into())
}

fn list(items: Vec<String>, when_empty: &str) -> String {
    if items.is_empty() {
        when_empty.into()
    } else {
        items.join(", ")
    }
}

/// `about` is the first line: which app, which version, on what.
pub fn report(snapshot: &Snapshot, about: &str) -> String {
    let unknown = || "unknown".to_string();
    let battery = &snapshot.battery;
    let batteries = [("", battery.single), ("left ", battery.left), ("right ", battery.right), ("case ", battery.case)]
        .into_iter()
        .filter_map(|(slot, battery)| {
            battery.map(|b| format!("{slot}{}%{}", b.level, if b.charging { " charging" } else { "" }))
        })
        .collect();
    let noise = snapshot.noise.map_or_else(
        || "none".to_string(),
        |n| format!("{}, level {}, voice {}", word(&n.mode), n.ambient_level, n.focus_on_voice),
    );
    let equalizer = snapshot.eq.as_ref().map_or_else(
        || "none".to_string(),
        |eq| {
            let clear_bass = if eq.clear_bass.is_some() { " and Clear Bass" } else { "" };
            format!("preset {}, {} bands{clear_bass}", eq.preset, eq.bands.len())
        },
    );
    let optimizer = snapshot.optimizer.map_or_else(
        || "none".to_string(),
        |o| format!("{}, {}", word(&o.phase), if o.available { "available" } else { "unavailable" }),
    );

    let mut lines = vec![
        about.to_string(),
        format!(
            "Model: {}, firmware {}",
            snapshot.model.clone().unwrap_or_else(unknown),
            snapshot.firmware.clone().unwrap_or_else(unknown)
        ),
        format!(
            "State: {}{}",
            word(&snapshot.phase),
            snapshot.codec.as_ref().map(|codec| format!(", codec {codec}")).unwrap_or_default()
        ),
        format!("Battery: {}", list(batteries, "unknown")),
        format!(
            "Noise control: {noise}; modes {}",
            list(snapshot.noise_modes.iter().map(word).collect(), "none")
        ),
        format!("Equalizer: {equalizer}"),
        format!(
            "Switches: {}",
            list(
                snapshot.switches.iter().map(|s| format!("{} {}", word(&s.id), if s.on { "on" } else { "off" })).collect(),
                "none"
            )
        ),
        format!(
            "Buttons: {}",
            list(snapshot.assignments.iter().map(|a| format!("{} → {}", a.key, a.function)).collect(), "none")
        ),
        format!("Optimizer: {optimizer}"),
        format!(
            "Paired devices: {}, {} connected",
            snapshot.devices.len(),
            snapshot.devices.iter().filter(|device| device.connected).count()
        ),
    ];
    if let Some(notice) = &snapshot.notice {
        lines.push(format!("Last issue: {notice}"));
    }
    lines.join("\n")
}

fn registry_text(name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 64];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if !status.is_ok() {
        return None;
    }
    let length = (size as usize / 2).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]).trim_end_matches('\0').to_owned())
}

/// "Windows 11 24H2 (build 26100)". Windows 11 still calls itself 10 in most
/// places; the build number is what tells them apart.
pub fn windows_version() -> String {
    let build = registry_text(w!("CurrentBuildNumber"));
    let name = match build.as_deref().and_then(|build| build.parse::<u32>().ok()) {
        Some(number) if number >= 22000 => "Windows 11",
        Some(_) => "Windows 10",
        None => "Windows",
    };
    let release = registry_text(w!("DisplayVersion")).map(|release| format!(" {release}")).unwrap_or_default();
    let build = build.map(|build| format!(" (build {build})")).unwrap_or_default();
    format!("{name}{release}{build}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Assignment, Battery, DeviceKind, NoiseMode, NoiseState, Optimizer, PairedDevice, Switch};
    use crate::session::{Batteries, Phase, SwitchState};

    #[test]
    fn the_report_says_what_is_known_and_nothing_personal() {
        let snapshot = Snapshot {
            phase: Phase::Connected,
            device_name: Some("Sam's buds".into()),
            model: Some("WF-1000XM5".into()),
            firmware: Some("6.1.0".into()),
            codec: Some("AAC".into()),
            battery: Batteries {
                left: Some(Battery { level: 90, charging: false }),
                right: Some(Battery { level: 100, charging: true }),
                case: Some(Battery { level: 53, charging: false }),
                ..Default::default()
            },
            noise: Some(NoiseState { mode: NoiseMode::Ambient, ambient_level: 20, focus_on_voice: false }),
            noise_modes: vec![NoiseMode::NoiseCancelling, NoiseMode::Ambient, NoiseMode::Off],
            switches: vec![SwitchState { id: Switch::Multipoint, on: true }],
            assignments: vec![Assignment {
                key: "left".into(),
                button: false,
                function: "noise_control".into(),
                options: vec!["noise_control".into(), "volume".into()],
            }],
            optimizer: Some(Optimizer { available: true, ..Default::default() }),
            devices: vec![
                PairedDevice {
                    address: "AA:BB:CC:DD:EE:FF".into(),
                    name: "Sam's phone".into(),
                    kind: DeviceKind::Phone,
                    connected: true,
                    source: true,
                },
                PairedDevice {
                    address: "11:22:33:44:55:66".into(),
                    name: "Work laptop".into(),
                    kind: DeviceKind::Computer,
                    connected: false,
                    source: false,
                },
            ],
            ..Snapshot::default()
        };
        let text = report(&snapshot, "Open Headphones Connect 0.0.0 (x64, installer), Windows 11");
        assert_eq!(
            text,
            "Open Headphones Connect 0.0.0 (x64, installer), Windows 11\n\
             Model: WF-1000XM5, firmware 6.1.0\n\
             State: connected, codec AAC\n\
             Battery: left 90%, right 100% charging, case 53%\n\
             Noise control: ambient, level 20, voice false; modes noise_cancelling, ambient, off\n\
             Equalizer: none\n\
             Switches: multipoint on\n\
             Buttons: left → noise_control\n\
             Optimizer: idle, available\n\
             Paired devices: 2, 1 connected"
        );
        for personal in ["Sam", "AA:BB", "11:22", "laptop"] {
            assert!(!text.contains(personal), "the report gives away {personal}");
        }
    }

    #[test]
    fn a_report_can_be_made_with_nothing_connected() {
        let text = report(&Snapshot { phase: Phase::NoDevice, ..Snapshot::default() }, "App");
        assert!(text.contains("State: no_device"));
        assert!(text.contains("Model: unknown, firmware unknown"));
        assert!(text.contains("Battery: unknown"));
    }

    #[test]
    fn windows_names_itself() {
        assert!(windows_version().starts_with("Windows"));
    }
}
