//! AIS decoder for seafarers' tools.
//!
//! Reads the `!AIVDM` / `!AIVDO` sentences an AIS receiver or transponder puts
//! out (NMEA 0183, ITU-R M.1371), joins multi-part messages, and decodes the
//! messages a bridge tool needs:
//!
//! | Message | Content |
//! |---|---|
//! | 1, 2, 3 | Class A position report |
//! | 5 | Class A static and voyage data (name, IMO, size, draught, destination, ETA) |
//! | 18 | Class B position report |
//! | 19 | Class B extended position report |
//! | 24 | Class B static data (parts A and B) |
//!
//! Every other message type is reported as [`Message::Other`] with its type
//! and MMSI, never as an error.
//!
//! A [`Decoder`] can be told to follow only certain ships
//! ([`Decoder::follow`]); everything else is dropped before it is decoded.
//!
//! No dependencies, no unsafe code, no network. Values the ship did not send
//! ("not available" in the standard) are `None`, never a made-up number.
#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::fmt;

/// Why a sentence was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AisError {
    /// Not an `!AIVDM` or `!AIVDO` sentence.
    NotAis,
    /// The fields of the sentence are not as the standard lays them out.
    Malformed(&'static str),
    /// The checksum after `*` does not match the sentence.
    Checksum { expected: u8, found: u8 },
    /// The payload is too short for its message type.
    TooShort { msg_type: u8, bits: usize },
}

impl fmt::Display for AisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AisError::NotAis => write!(f, "not an AIVDM/AIVDO sentence"),
            AisError::Malformed(why) => write!(f, "malformed sentence: {why}"),
            AisError::Checksum { expected, found } => write!(f, "checksum {found:02X}, expected {expected:02X}"),
            AisError::TooShort { msg_type, bits } => write!(f, "message {msg_type} too short ({bits} bits)"),
        }
    }
}
impl std::error::Error for AisError {}

/// Navigational status of a Class A ship (message 1, 2, 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStatus {
    UnderWayUsingEngine,
    AtAnchor,
    NotUnderCommand,
    RestrictedManoeuvrability,
    ConstrainedByDraught,
    Moored,
    Aground,
    EngagedInFishing,
    UnderWaySailing,
    /// Codes 9 to 14 (reserved, AIS-SART and others).
    Other(u8),
    NotDefined,
}

impl NavStatus {
    fn from_code(c: u8) -> Self {
        match c {
            0 => Self::UnderWayUsingEngine,
            1 => Self::AtAnchor,
            2 => Self::NotUnderCommand,
            3 => Self::RestrictedManoeuvrability,
            4 => Self::ConstrainedByDraught,
            5 => Self::Moored,
            6 => Self::Aground,
            7 => Self::EngagedInFishing,
            8 => Self::UnderWaySailing,
            15 => Self::NotDefined,
            n => Self::Other(n),
        }
    }
    /// The status in plain words.
    pub fn text(&self) -> &'static str {
        match self {
            Self::UnderWayUsingEngine => "under way using engine",
            Self::AtAnchor => "at anchor",
            Self::NotUnderCommand => "not under command",
            Self::RestrictedManoeuvrability => "restricted in her ability to manoeuvre",
            Self::ConstrainedByDraught => "constrained by her draught",
            Self::Moored => "moored",
            Self::Aground => "aground",
            Self::EngagedInFishing => "engaged in fishing",
            Self::UnderWaySailing => "under way sailing",
            Self::Other(_) => "other",
            Self::NotDefined => "not defined",
        }
    }
}

/// A position report (messages 1, 2, 3, 18, 19).
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub msg_type: u8,
    pub mmsi: u32,
    /// Class A only.
    pub nav_status: Option<NavStatus>,
    /// Degrees, north positive.
    pub lat: Option<f64>,
    /// Degrees, east positive.
    pub lon: Option<f64>,
    /// Speed over ground, knots. 102.2 means "102.2 knots or more".
    pub sog: Option<f64>,
    /// Course over ground, degrees true.
    pub cog: Option<f64>,
    /// True heading, degrees.
    pub heading: Option<u16>,
    /// Rate of turn, degrees per minute, starboard positive (Class A only).
    pub rot: Option<f64>,
    /// Second of the UTC minute when the position was taken (0 to 59).
    pub utc_second: Option<u8>,
    /// true = position accuracy better than 10 m.
    pub accurate: bool,
}

/// The ETA the ship's officer typed into the AIS (message 5). No year is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Eta {
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub hour: Option<u8>,
    pub minute: Option<u8>,
}

/// Static and voyage data (message 5; message 19 and 24 carry part of it).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StaticData {
    pub msg_type: u8,
    pub mmsi: u32,
    pub imo: Option<u32>,
    pub call_sign: Option<String>,
    pub name: Option<String>,
    /// Ship and cargo type code (for example 70 to 79 = cargo ship, 80 to 89 = tanker).
    pub ship_type: Option<u8>,
    /// Metres from the position antenna to bow, stern, port side, starboard side.
    pub to_bow: Option<u16>,
    pub to_stern: Option<u16>,
    pub to_port: Option<u16>,
    pub to_starboard: Option<u16>,
    pub eta: Option<Eta>,
    /// Present maximum static draught, metres.
    pub draught: Option<f64>,
    /// As typed on board: free text, often shortened.
    pub destination: Option<String>,
}

impl StaticData {
    /// Length overall as the AIS reports it (bow + stern distances), metres.
    pub fn length(&self) -> Option<u16> {
        Some(self.to_bow? + self.to_stern?)
    }
    /// Breadth as the AIS reports it (port + starboard distances), metres.
    pub fn beam(&self) -> Option<u16> {
        Some(self.to_port? + self.to_starboard?)
    }
}

/// One decoded AIS message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Position(Position),
    Static(StaticData),
    /// A message type this library does not decode further.
    Other { msg_type: u8, mmsi: u32 },
}

impl Message {
    pub fn mmsi(&self) -> u32 {
        match self {
            Message::Position(p) => p.mmsi,
            Message::Static(s) => s.mmsi,
            Message::Other { mmsi, .. } => *mmsi,
        }
    }
}

/// The payload of an AIS message as bits.
struct Bits {
    bits: Vec<bool>,
}

impl Bits {
    fn from_payload(payload: &str, fill: usize) -> Result<Self, AisError> {
        let mut bits = Vec::with_capacity(payload.len() * 6);
        for c in payload.bytes() {
            let v = match c {
                48..=87 => c - 48,
                96..=119 => c - 56,
                _ => return Err(AisError::Malformed("character outside the AIS alphabet")),
            };
            for i in (0..6).rev() {
                bits.push((v >> i) & 1 == 1);
            }
        }
        if fill > 5 || fill > bits.len() {
            return Err(AisError::Malformed("fill bits"));
        }
        bits.truncate(bits.len() - fill);
        Ok(Self { bits })
    }
    fn len(&self) -> usize {
        self.bits.len()
    }
    /// Unsigned value; bits past the end of the payload read as zero.
    fn u(&self, start: usize, len: usize) -> u32 {
        let mut v = 0u32;
        for i in start..start + len {
            v = (v << 1) | u32::from(self.bits.get(i).copied().unwrap_or(false));
        }
        v
    }
    /// Signed value (two's complement).
    fn i(&self, start: usize, len: usize) -> i32 {
        let v = self.u(start, len);
        if len < 32 && v & (1 << (len - 1)) != 0 {
            (v as i64 - (1i64 << len)) as i32
        } else {
            v as i32
        }
    }
    /// Six-bit text; trailing `@` and spaces removed. Empty = not available.
    fn text(&self, start: usize, len: usize) -> Option<String> {
        let mut s = String::with_capacity(len / 6);
        for k in 0..len / 6 {
            let v = self.u(start + k * 6, 6) as u8;
            if v == 0 {
                break; // '@' ends the text
            }
            s.push(if v < 32 { (v + 64) as char } else { v as char });
        }
        let t = s.trim_end().to_string();
        if t.is_empty() { None } else { Some(t) }
    }
}

fn lon(raw: i32) -> Option<f64> {
    (raw != 0x6791AC0 && raw.abs() <= 180 * 600_000).then(|| raw as f64 / 600_000.0)
}
fn lat(raw: i32) -> Option<f64> {
    (raw != 0x3412140 && raw.abs() <= 90 * 600_000).then(|| raw as f64 / 600_000.0)
}
fn sog(raw: u32) -> Option<f64> {
    (raw != 1023).then(|| raw as f64 / 10.0)
}
fn cog(raw: u32) -> Option<f64> {
    (raw < 3600).then(|| raw as f64 / 10.0)
}
fn heading(raw: u32) -> Option<u16> {
    (raw < 360).then_some(raw as u16)
}
fn second(raw: u32) -> Option<u8> {
    (raw < 60).then_some(raw as u8)
}
fn nonzero16(raw: u32) -> Option<u16> {
    (raw != 0).then_some(raw as u16)
}
/// Rate of turn from the 8-bit AIS value: ROT = (value / 4.733)^2, sign kept.
fn rot(raw: i32) -> Option<f64> {
    match raw {
        -128 => None,
        127 | -127 => None, // turning at more than 5 deg per 30 s, no figure
        v => {
            let r = (v as f64 / 4.733).powi(2);
            Some(if v < 0 { -r } else { r })
        }
    }
}

fn need(b: &Bits, msg_type: u8, bits: usize) -> Result<(), AisError> {
    if b.len() < bits { Err(AisError::TooShort { msg_type, bits: b.len() }) } else { Ok(()) }
}

fn decode_bits(b: &Bits) -> Result<Message, AisError> {
    if b.len() < 38 {
        return Err(AisError::TooShort { msg_type: 0, bits: b.len() });
    }
    let t = b.u(0, 6) as u8;
    let mmsi = b.u(8, 30);
    Ok(match t {
        1..=3 => {
            need(b, t, 149)?;
            Message::Position(Position {
                msg_type: t,
                mmsi,
                nav_status: Some(NavStatus::from_code(b.u(38, 4) as u8)),
                rot: rot(b.i(42, 8)),
                sog: sog(b.u(50, 10)),
                accurate: b.u(60, 1) == 1,
                lon: lon(b.i(61, 28)),
                lat: lat(b.i(89, 27)),
                cog: cog(b.u(116, 12)),
                heading: heading(b.u(128, 9)),
                utc_second: second(b.u(137, 6)),
            })
        }
        18 | 19 => {
            need(b, t, 139)?;
            let p = Position {
                msg_type: t,
                mmsi,
                nav_status: None,
                rot: None,
                sog: sog(b.u(46, 10)),
                accurate: b.u(56, 1) == 1,
                lon: lon(b.i(57, 28)),
                lat: lat(b.i(85, 27)),
                cog: cog(b.u(112, 12)),
                heading: heading(b.u(124, 9)),
                utc_second: second(b.u(133, 6)),
            };
            Message::Position(p)
        }
        5 => {
            need(b, t, 420)?;
            let (mo, d, h, mi) = (b.u(274, 4) as u8, b.u(278, 5) as u8, b.u(283, 5) as u8, b.u(288, 6) as u8);
            let eta = Eta {
                month: (1..=12).contains(&mo).then_some(mo),
                day: (1..=31).contains(&d).then_some(d),
                hour: (h < 24).then_some(h),
                minute: (mi < 60).then_some(mi),
            };
            let st = b.u(232, 8) as u8;
            let dr = b.u(294, 8);
            Message::Static(StaticData {
                msg_type: 5,
                mmsi,
                imo: Some(b.u(40, 30)).filter(|v| *v != 0),
                call_sign: b.text(70, 42),
                name: b.text(112, 120),
                ship_type: (st != 0).then_some(st),
                to_bow: nonzero16(b.u(240, 9)),
                to_stern: nonzero16(b.u(249, 9)),
                to_port: nonzero16(b.u(258, 6)),
                to_starboard: nonzero16(b.u(264, 6)),
                eta: (eta.month.is_some() || eta.day.is_some() || eta.hour.is_some() || eta.minute.is_some()).then_some(eta),
                draught: (dr != 0).then(|| dr as f64 / 10.0),
                destination: b.text(302, 120),
            })
        }
        24 => {
            need(b, t, 160)?;
            let mut s = StaticData { msg_type: 24, mmsi, ..Default::default() };
            match b.u(38, 2) {
                0 => s.name = b.text(40, 120),
                1 => {
                    need(b, t, 162)?;
                    let st = b.u(40, 8) as u8;
                    s.ship_type = (st != 0).then_some(st);
                    s.call_sign = b.text(90, 42);
                    // An auxiliary craft (MMSI 98xxxxxxx) sends its mother ship's MMSI here instead of dimensions.
                    if mmsi / 10_000_000 != 98 {
                        s.to_bow = nonzero16(b.u(132, 9));
                        s.to_stern = nonzero16(b.u(141, 9));
                        s.to_port = nonzero16(b.u(150, 6));
                        s.to_starboard = nonzero16(b.u(156, 6));
                    }
                }
                _ => return Ok(Message::Other { msg_type: 24, mmsi }),
            }
            Message::Static(s)
        }
        _ => Message::Other { msg_type: t, mmsi },
    })
}

/// Message 19 also carries the name, type and dimensions of a Class B ship.
fn static_of_19(b: &Bits, mmsi: u32) -> Option<StaticData> {
    if b.len() < 301 {
        return None;
    }
    let st = b.u(263, 8) as u8;
    Some(StaticData {
        msg_type: 19,
        mmsi,
        name: b.text(143, 120),
        ship_type: (st != 0).then_some(st),
        to_bow: nonzero16(b.u(271, 9)),
        to_stern: nonzero16(b.u(280, 9)),
        to_port: nonzero16(b.u(289, 6)),
        to_starboard: nonzero16(b.u(295, 6)),
        ..Default::default()
    })
}

/// One `!AIVDM` / `!AIVDO` sentence taken apart (not yet decoded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    /// true for `!AIVDO` (own ship), false for `!AIVDM` (other ships).
    pub own_ship: bool,
    pub parts: u8,
    pub part: u8,
    pub sequence: Option<u8>,
    pub channel: Option<char>,
    pub payload: String,
    pub fill: u8,
}

/// The NMEA checksum: exclusive-or of every character between `!` and `*`.
pub fn checksum(body: &str) -> u8 {
    body.bytes().fold(0, |a, c| a ^ c)
}

/// Takes one sentence apart and checks its checksum. Leading tag blocks
/// (`\...\`) and anything before the `!` are ignored.
pub fn parse_sentence(line: &str) -> Result<Sentence, AisError> {
    let line = line.trim();
    let start = line.find('!').ok_or(AisError::NotAis)?;
    let line = &line[start + 1..];
    let (body, sum) = line.split_once('*').ok_or(AisError::Malformed("no checksum"))?;
    let found = u8::from_str_radix(sum.get(..2).ok_or(AisError::Malformed("checksum"))?, 16).map_err(|_| AisError::Malformed("checksum"))?;
    let f: Vec<&str> = body.split(',').collect();
    let own_ship = match f.first() {
        Some(t) if t.len() == 5 && t.ends_with("VDM") => false,
        Some(t) if t.len() == 5 && t.ends_with("VDO") => true,
        _ => return Err(AisError::NotAis),
    };
    let expected = checksum(body);
    if expected != found {
        return Err(AisError::Checksum { expected, found });
    }
    if f.len() != 7 {
        return Err(AisError::Malformed("field count"));
    }
    let num = |s: &str, what| s.parse::<u8>().map_err(|_| AisError::Malformed(what));
    let (parts, part) = (num(f[1], "number of parts")?, num(f[2], "part number")?);
    if parts == 0 || part == 0 || part > parts || parts > 9 {
        return Err(AisError::Malformed("part numbers"));
    }
    Ok(Sentence {
        own_ship,
        parts,
        part,
        sequence: f[3].parse().ok(),
        channel: f[4].chars().next(),
        payload: f[5].to_string(),
        fill: num(f[6], "fill bits")?,
    })
}

struct Pending {
    parts: u8,
    next: u8,
    payload: String,
}

/// Decodes a stream of AIS sentences. Keeps the unfinished multi-part
/// messages between calls, so feed it the lines in the order received.
#[derive(Default)]
pub struct Decoder {
    pending: HashMap<(Option<u8>, Option<char>), Pending>,
    follow: Option<HashSet<u32>>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Follow only these ships (by MMSI). Messages from any other ship are
    /// dropped as soon as the MMSI is read, before the rest is decoded.
    /// An empty list means follow every ship again.
    pub fn follow(&mut self, mmsi: impl IntoIterator<Item = u32>) -> &mut Self {
        let set: HashSet<u32> = mmsi.into_iter().collect();
        self.follow = if set.is_empty() { None } else { Some(set) };
        self
    }

    /// Feed one line. Returns:
    /// - `Ok(vec![])`: accepted, nothing to report yet (part of a longer
    ///   message, or a ship that is not followed);
    /// - `Ok(messages)`: one message, or two for message 19 (its position and its ship data);
    /// - `Err(..)`: the line was not a good AIS sentence. The decoder stays usable.
    pub fn feed(&mut self, line: &str) -> Result<Vec<Message>, AisError> {
        let s = parse_sentence(line)?;
        let (payload, fill) = if s.parts == 1 {
            (s.payload, s.fill)
        } else {
            let key = (s.sequence, s.channel);
            if s.part == 1 {
                self.pending.insert(key, Pending { parts: s.parts, next: 2, payload: s.payload });
                return Ok(vec![]);
            }
            match self.pending.get_mut(&key) {
                Some(p) if p.parts == s.parts && p.next == s.part => {
                    p.payload.push_str(&s.payload);
                    p.next += 1;
                    if s.part < s.parts {
                        return Ok(vec![]);
                    }
                }
                _ => {
                    self.pending.remove(&key);
                    return Err(AisError::Malformed("part received out of order"));
                }
            }
            (self.pending.remove(&key).map(|p| p.payload).unwrap_or_default(), s.fill)
        };
        let bits = Bits::from_payload(&payload, fill as usize)?;
        if let Some(set) = &self.follow {
            if bits.len() < 38 || !set.contains(&bits.u(8, 30)) {
                return Ok(vec![]);
            }
        }
        let m = decode_bits(&bits)?;
        let mut out = vec![];
        if let Message::Position(p) = &m {
            if p.msg_type == 19 {
                if let Some(st) = static_of_19(&bits, p.mmsi) {
                    out.push(m);
                    out.push(Message::Static(st));
                    return Ok(out);
                }
            }
        }
        out.push(m);
        Ok(out)
    }

    /// Multi-part messages still waiting for their last part.
    pub fn unfinished(&self) -> usize {
        self.pending.len()
    }
}

/// Decodes one complete single-part sentence.
pub fn decode_line(line: &str) -> Result<Vec<Message>, AisError> {
    Decoder::new().feed(line)
}
