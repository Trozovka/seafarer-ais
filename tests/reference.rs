//! Reference sentences. The expected figures were checked against an
//! independent decoder (pyais) on 1 Dec 2026; the first two are the worked
//! examples in the GPSD "AIVDM/AIVDO protocol decoding" document.
use seafarer_ais::*;

fn one(line: &str) -> Message {
    let mut v = decode_line(line).expect("good sentence");
    assert_eq!(v.len(), 1);
    v.remove(0)
}
fn close(a: Option<f64>, b: f64) {
    let a = a.expect("value present");
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

#[test]
fn class_a_position_moored() {
    let Message::Position(p) = one("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C") else { panic!() };
    assert_eq!(p.msg_type, 1);
    assert_eq!(p.mmsi, 477553000);
    assert_eq!(p.nav_status, Some(NavStatus::Moored));
    close(p.sog, 0.0);
    close(p.lon, -122.345833);
    close(p.lat, 47.582833);
    close(p.cog, 51.0);
    assert_eq!(p.heading, Some(181));
    assert_eq!(p.utc_second, Some(15));
    close(p.rot, 0.0);
    assert!(!p.accurate);
}

#[test]
fn class_a_position_no_heading_no_rate_of_turn() {
    let Message::Position(p) = one("!AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0*26") else { panic!() };
    assert_eq!(p.mmsi, 244670316);
    assert_eq!(p.nav_status, Some(NavStatus::NotDefined));
    assert_eq!(p.heading, None, "511 means not available");
    assert_eq!(p.rot, None, "-128 means not available");
    close(p.lon, 4.379285);
    close(p.lat, 51.89475);
    close(p.cog, 70.6);
    assert!(p.accurate);
}

#[test]
fn class_a_restricted_manoeuvrability() {
    let Message::Position(p) = one("!AIVDM,1,1,,A,15M67FC000G?ufbE`FepT@3n00Sa,0*5F") else { panic!() };
    assert_eq!(p.mmsi, 366053209);
    assert_eq!(p.nav_status, Some(NavStatus::RestrictedManoeuvrability));
    close(p.lon, -122.341618);
    close(p.lat, 37.802118);
    close(p.cog, 219.3);
    assert_eq!(p.heading, Some(1));
    assert_eq!(p.utc_second, Some(59));
}

#[test]
fn static_and_voyage_data_in_two_parts() {
    let mut d = Decoder::new();
    assert!(d.feed("!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0*1C").unwrap().is_empty());
    assert_eq!(d.unfinished(), 1);
    let v = d.feed("!AIVDM,2,2,1,A,88888888880,2*25").unwrap();
    assert_eq!(d.unfinished(), 0);
    let Message::Static(s) = &v[0] else { panic!() };
    assert_eq!(s.mmsi, 351759000);
    assert_eq!(s.imo, Some(9134270));
    assert_eq!(s.call_sign.as_deref(), Some("3FOF8"));
    assert_eq!(s.name.as_deref(), Some("EVER DIADEM"));
    assert_eq!(s.ship_type, Some(70));
    assert_eq!((s.to_bow, s.to_stern, s.to_port, s.to_starboard), (Some(225), Some(70), Some(1), Some(31)));
    assert_eq!(s.length(), Some(295));
    assert_eq!(s.beam(), Some(32));
    assert_eq!(s.eta, Some(Eta { month: Some(5), day: Some(15), hour: Some(14), minute: Some(0) }));
    assert_eq!(s.draught, Some(12.2));
    assert_eq!(s.destination.as_deref(), Some("NEW YORK"));
}

#[test]
fn class_b_position() {
    let Message::Position(p) = one("!AIVDM,1,1,,A,B52K>;h00Fc>jpUlNV@ikwpUoP06,0*4C") else { panic!() };
    assert_eq!(p.msg_type, 18);
    assert_eq!(p.mmsi, 338087471);
    assert_eq!(p.nav_status, None);
    close(p.sog, 0.1);
    close(p.lon, -74.072132);
    close(p.lat, 40.68454);
    close(p.cog, 79.6);
    assert_eq!(p.heading, None);
    assert_eq!(p.utc_second, Some(49));
}

#[test]
fn class_b_extended_gives_position_and_ship_data() {
    let v = decode_line("!AIVDM,1,1,,B,C5N3SRgPEnJGEBT>NhWAwwo862PaLELTBJ:V00000000S0D:R220,0*0B").unwrap();
    assert_eq!(v.len(), 2);
    let Message::Position(p) = &v[0] else { panic!() };
    assert_eq!(p.mmsi, 367059850);
    close(p.sog, 8.7);
    close(p.lon, -88.810392);
    close(p.lat, 29.543695);
    close(p.cog, 335.9);
    let Message::Static(s) = &v[1] else { panic!() };
    assert_eq!(s.name.as_deref(), Some("CAPT.J.RIMES"));
    assert_eq!(s.ship_type, Some(70));
    assert_eq!((s.to_bow, s.to_stern, s.to_port, s.to_starboard), (Some(5), Some(21), Some(4), Some(4)));
}

#[test]
fn class_b_static_parts_a_and_b() {
    let Message::Static(a) = one("!AIVDM,1,1,,B,H42O55i18tMET00000000000000,2*6E") else { panic!() };
    assert_eq!(a.mmsi, 271041815);
    assert_eq!(a.name.as_deref(), Some("PROGUY"));
    let Message::Static(b) = one("!AIVDM,1,1,,B,H42O55lti4hhhilD3nink000?050,0*43") else { panic!() };
    assert_eq!(b.ship_type, Some(60));
    assert_eq!(b.call_sign.as_deref(), Some("TC6163"));
    assert_eq!((b.to_bow, b.to_stern, b.to_port, b.to_starboard), (None, Some(15), None, Some(5)), "0 means not available");
}

#[test]
fn other_message_types_are_reported_not_refused() {
    assert_eq!(one("!AIVDM,1,1,,A,402OviQuMGCqWrRO9>E6fE700@GO,0*4C"), Message::Other { msg_type: 4, mmsi: 2621126 });
}

#[test]
fn following_one_ship_drops_all_others() {
    let lines = [
        "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C",
        "!AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0*26",
        "!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0*1C",
        "!AIVDM,2,2,1,A,88888888880,2*25",
        "!AIVDM,1,1,,A,B52K>;h00Fc>jpUlNV@ikwpUoP06,0*4C",
    ];
    let mut d = Decoder::new();
    d.follow([351759000]);
    let got: Vec<Message> = lines.iter().flat_map(|l| d.feed(l).unwrap()).collect();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].mmsi(), 351759000);
    d.follow([]);
    assert_eq!(lines.iter().flat_map(|l| d.feed(l).unwrap()).count(), 4, "an empty list follows every ship again");
}

#[test]
fn bad_lines_are_refused_and_the_decoder_carries_on() {
    let mut d = Decoder::new();
    assert_eq!(d.feed("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"), Err(AisError::NotAis));
    assert!(matches!(d.feed("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5D"), Err(AisError::Checksum { expected: 0x5C, found: 0x5D })));
    assert!(matches!(d.feed("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0"), Err(AisError::Malformed(_))));
    // second part without its first part
    assert!(matches!(d.feed("!AIVDM,2,2,1,A,88888888880,2*25"), Err(AisError::Malformed(_))));
    // a cut-off position report: right checksum, too few bits
    let body = "AIVDM,1,1,,B,177KQJ5000G?,0";
    assert!(matches!(d.feed(&format!("!{body}*{:02X}", checksum(body))), Err(AisError::TooShort { msg_type: 1, .. })));
    // still works afterwards
    assert_eq!(d.feed("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C").unwrap().len(), 1);
    // a tag block in front (as some receivers add) is ignored
    assert_eq!(d.feed("\\s:station1,c:1700000000*5A\\!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C").unwrap().len(), 1);
}

#[test]
fn status_in_plain_words() {
    assert_eq!(NavStatus::Moored.text(), "moored");
    assert_eq!(NavStatus::AtAnchor.text(), "at anchor");
}
