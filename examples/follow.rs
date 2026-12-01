//! Follow one ship (or all) from a stream of AIS sentences.
//!
//!   cargo run --example follow -- 351759000 < ais.log
//!   nc 192.168.1.50 10110 | cargo run --example follow
//!
//! With one or more MMSI numbers only those ships are shown.
use seafarer_ais::{Decoder, Message};
use std::io::{self, BufRead};

fn show<T: std::fmt::Display>(v: &Option<T>) -> String {
    v.as_ref().map(|x| x.to_string()).unwrap_or_else(|| "-".into())
}

fn main() {
    let mmsi: Vec<u32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let mut d = Decoder::new();
    d.follow(mmsi);
    let (mut bad, mut lines) = (0u64, 0u64);
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        lines += 1;
        match d.feed(&line) {
            Ok(msgs) => {
                for m in msgs {
                    match m {
                        Message::Position(p) => println!(
                            "{}  position  lat {}  lon {}  sog {} kn  cog {}  hdg {}  {}",
                            p.mmsi, show(&p.lat.map(|v| format!("{v:.5}"))), show(&p.lon.map(|v| format!("{v:.5}"))),
                            show(&p.sog), show(&p.cog), show(&p.heading), p.nav_status.map(|s| s.text()).unwrap_or("")
                        ),
                        Message::Static(s) => println!(
                            "{}  ship      {}  IMO {}  call sign {}  {} x {} m  draught {} m  to {}  ETA {}",
                            s.mmsi, show(&s.name), show(&s.imo), show(&s.call_sign), show(&s.length()), show(&s.beam()), show(&s.draught), show(&s.destination),
                            s.eta.map(|e| format!("{}-{} {}:{:02} UTC", show(&e.month), show(&e.day), show(&e.hour), e.minute.unwrap_or(0))).unwrap_or_else(|| "-".into())
                        ),
                        Message::Other { .. } => {}
                    }
                }
            }
            Err(_) => bad += 1,
        }
    }
    eprintln!("{lines} lines read, {bad} not usable");
}
