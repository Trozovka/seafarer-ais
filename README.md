# seafarer-ais

AIS decoder with a one-ship filter. It reads the sentences an AIS receiver puts out and turns them into positions, ship particulars, destination and ETA. Written in Rust, no dependencies.

By John Winsome Munar, Master Mariner ([captainmunar.com](https://captainmunar.com) · [GitHub](https://github.com/Trozovka)). Free and open source (MIT or Apache 2.0, your choice).

---

## For seafarers

**What it is.** The AIS on the bridge sends out lines of text that look like this:

```
!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C
```

This program reads those lines and tells you what they say: which ship, where she is, her speed and course, and, from the voyage data, her name, size, draught, destination and the ETA her officer typed in.

**Follow one ship.** Give it the MMSI of the ship you care about and it ignores every other ship. That is the point of it: no screen full of targets.

**What it is not.** It is a building block for other programs (mine and anyone's). It has no chart and no window. It is not a navigation instrument: the AIS display and the radar on the bridge remain the tools for collision avoidance.

**Good to know about AIS data.**
- Destination and ETA are typed by hand on each ship. They are often short forms, and often out of date.
- A value the ship did not send is shown as "-", never as a guess.
- AIS does not send the year of the ETA, only month, day, hour and minute.

**Try it** (needs Rust, from rustup.rs):

```
git clone https://github.com/Trozovka/seafarer-ais
cd seafarer-ais
cargo run --example follow -- 351759000 < your-ais-log.txt
```

Leave out the number to see every ship in the file.

---

## For developers

```toml
[dependencies]
seafarer-ais = { git = "https://github.com/Trozovka/seafarer-ais" }
```

```rust
use seafarer_ais::{Decoder, Message};

let mut decoder = Decoder::new();
decoder.follow([351759000]); // optional: only this MMSI

for line in lines {
    match decoder.feed(line) {
        Ok(messages) => for m in messages {
            match m {
                Message::Position(p) => println!("{} {:?} {:?}", p.mmsi, p.lat, p.lon),
                Message::Static(s) => println!("{} {:?} to {:?}", s.mmsi, s.name, s.destination),
                Message::Other { .. } => {}
            }
        },
        Err(e) => eprintln!("skipped: {e}"),
    }
}
```

### What is decoded

| Message | Content | Type returned |
|---|---|---|
| 1, 2, 3 | Class A position report | `Position` |
| 5 | Class A static and voyage data | `StaticData` |
| 18 | Class B position report | `Position` |
| 19 | Class B extended position report | `Position` and `StaticData` |
| 24 | Class B static data, parts A and B | `StaticData` |
| any other | type and MMSI only | `Message::Other` |

### Design

- **`Decoder::feed(line)`** takes one NMEA line. It checks the checksum, joins multi-part messages (keyed by sequence id and channel, parts must arrive in order), and returns zero, one or two messages. A bad line is an `Err`; the decoder stays usable.
- **Filter before decode.** With `follow`, the MMSI is read from bits 8 to 37 and the message is dropped at once if it is not wanted.
- **"Not available" is `None`.** The sentinels of ITU-R M.1371 (longitude 181, latitude 91, speed 1023, course 3600, heading 511, rate of turn -128, zero dimensions, zero draught, IMO 0, ETA month 0 and so on) never come out as numbers.
- **Units.** Latitude and longitude in degrees (north and east positive), speed in knots, course and heading in degrees true, rate of turn in degrees per minute (starboard positive), lengths and draught in metres.
- Leading tag blocks (`\s:...\`) are skipped. `!AIVDO` (own ship) is accepted as well as `!AIVDM`.
- No dependencies, `#![forbid(unsafe_code)]`, no network, no clock.

### Limits

- Message types other than those in the table are not decoded.
- Multi-part messages whose parts arrive out of order are refused, not reordered.
- There is no timeout on an unfinished multi-part message; a new first part with the same sequence id and channel replaces it.
- Message 24 parts A and B are returned separately; joining them per MMSI is left to the caller.

### Tests

`cargo test` runs 11 tests on real sentences. The expected figures were compared with an independent decoder (pyais) on 1 December 2026. Two of the sentences are the worked examples in the GPSD document "AIVDM/AIVDO protocol decoding".

### Standards

ITU-R M.1371-5 (AIS message contents), IEC 61162-1 / NMEA 0183 (sentence format).

Keywords: AIS decoder, AIVDM, AIVDO, NMEA 0183, Rust, MMSI filter, ship tracking, vessel position, maritime.
