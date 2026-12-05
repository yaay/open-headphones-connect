//! Qualcomm's GAIA, version 3, as it travels over a serial channel: the envelope that
//! Sennheiser's commands ([`super::sennheiser`]) come in.
//!
//! ```text
//! FF | version 03 | flags 00 | length | vendor (2, big-endian) | command (2, big-endian) | payload
//! ```
//!
//! `length` counts the payload alone, and nothing follows the payload. A command id is three
//! fields: seven bits of feature, two of packet type, seven of the command's number within the
//! feature. GAIA also has a checksum and a two-byte length, each behind a flag; no headphones
//! this app talks to were ever seen to set one, so a frame with a flag set is not read.

const START: u8 = 0xFF;
const VERSION: u8 = 0x03;
const HEADER: usize = 8;
pub const QUALCOMM: u16 = 0x001D;
pub const SENNHEISER: u16 = 0x0495;

/// What a packet is: the two type bits of its command id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Command,
    /// Something the device says unasked, once that feature's notifications are registered for.
    Notification,
    Response,
    /// In place of a response, with one byte of reason.
    Error,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frame {
    pub vendor: u16,
    pub command: u16,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn kind(&self) -> Kind {
        match (self.command >> 7) & 0b11 {
            0 => Kind::Command,
            1 => Kind::Notification,
            2 => Kind::Response,
            _ => Kind::Error,
        }
    }

    /// The command this answers, or for a notification the command that reads the same thing:
    /// the id with its type bits cleared.
    pub fn about(&self) -> u16 {
        self.command & !0x0180
    }
}

pub const fn response(command: u16) -> u16 {
    command | 0x0100
}

pub const fn error(command: u16) -> u16 {
    command | 0x0180
}

pub const fn notification(command: u16) -> u16 {
    command | 0x0080
}

/// # Panics
/// With a payload over 254 bytes, which no command here comes near.
pub fn pack(vendor: u16, command: u16, payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() < 255, "a GAIA payload is at most 254 bytes");
    let mut out = vec![START, VERSION, 0, payload.len() as u8];
    out.extend(vendor.to_be_bytes());
    out.extend(command.to_be_bytes());
    out.extend(payload);
    out
}

/// Puts frames together from bytes as they come off the channel, in whatever pieces.
#[derive(Default)]
pub struct Reassembler {
    buffer: Vec<u8>,
}

impl Reassembler {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Frame> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            // Anything before a start byte is noise.
            let start = self.buffer.iter().position(|&b| b == START).unwrap_or(self.buffer.len());
            self.buffer.drain(..start);
            if self.buffer.len() < HEADER {
                break;
            }
            let vendor = u16::from_be_bytes([self.buffer[4], self.buffer[5]]);
            // Version 4 is what some headphones answer in after being asked to; it reads the same.
            let header = matches!(self.buffer[1], 3 | 4) && self.buffer[2] == 0 && matches!(vendor, SENNHEISER | QUALCOMM);
            if !header {
                // A stray FF, which must not be taken for a frame with some great length.
                self.buffer.remove(0);
                continue;
            }
            let total = HEADER + usize::from(self.buffer[3]);
            if self.buffer.len() < total {
                break;
            }
            let frame: Vec<u8> = self.buffer.drain(..total).collect();
            frames.push(Frame {
                vendor,
                command: u16::from_be_bytes([frame[6], frame[7]]),
                payload: frame[HEADER..].to_vec(),
            });
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace().map(|byte| u8::from_str_radix(byte, 16).unwrap()).collect()
    }

    // The frames here were captured from a MOMENTUM 4 on firmware 3.37.3 by
    // Ariazonaa/momentum-control (MIT).

    #[test]
    fn packs_what_the_headphones_were_sent() {
        assert_eq!(pack(SENNHEISER, 0x0603, &[]), hex("FF 03 00 00 04 95 06 03"));
        assert_eq!(pack(SENNHEISER, 0x1A04, &[1]), hex("FF 03 00 01 04 95 1A 04 01"));
    }

    #[test]
    fn reads_frames_in_pieces_and_after_noise() {
        // Noise with a stray FF in it, the battery at 100 %, then an empty acknowledgement.
        let stream = hex("00 FF 12 FF 03 00 01 04 95 07 03 64 FF 03 00 00 04 95 1B 04");
        let mut reassembler = Reassembler::default();
        let mut frames = Vec::new();
        for piece in stream.chunks(3) {
            frames.extend(reassembler.feed(piece));
        }
        assert_eq!(
            frames,
            [
                Frame { vendor: SENNHEISER, command: 0x0703, payload: vec![100] },
                Frame { vendor: SENNHEISER, command: 0x1B04, payload: vec![] },
            ]
        );
        assert_eq!((frames[0].kind(), frames[0].about()), (Kind::Response, 0x0603));
    }

    #[test]
    fn tells_the_kinds_of_packet_apart() {
        let kind = |command| Frame { vendor: SENNHEISER, command, payload: vec![] }.kind();
        assert_eq!(kind(0x1A05), Kind::Command);
        assert_eq!(kind(notification(0x1A05)), Kind::Notification);
        assert_eq!(kind(response(0x1A05)), Kind::Response);
        assert_eq!(kind(error(0x1A03)), Kind::Error);
        assert_eq!(error(0x1A03), 0x1B83);
    }

    #[test]
    fn does_not_read_a_frame_with_a_flag_set() {
        assert!(Reassembler::default().feed(&hex("FF 03 01 01 04 95 07 03 64 0A")).is_empty());
    }
}
