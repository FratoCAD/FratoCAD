//! Everything a title block can show, with invented firms and places, and logos of every shape.

use std::error::Error;
use std::sync::Arc;

use frato_drawing::{Change, Firm, Logo, ProjectText, Punch, SheetSettings};

/// The logos by name, each as it would come from a file.
pub fn logos() -> Vec<(&'static str, String)> {
    let svg = |width: u32, height: u32, inside: &str| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\">{inside}</svg>"
        )
    };
    let roof = "<path d=\"M5 60 L50 12 L95 60 L85 60 L50 24 L15 60 Z\" fill=\"#7a3b12\"/>\
        <rect x=\"22\" y=\"58\" width=\"8\" height=\"32\" fill=\"#2f5d3a\"/>\
        <rect x=\"70\" y=\"58\" width=\"8\" height=\"32\" fill=\"#2f5d3a\"/>\
        <rect x=\"22\" y=\"66\" width=\"56\" height=\"7\" fill=\"#2f5d3a\" opacity=\"0.6\"/>";
    let beam = "<rect width=\"900\" height=\"60\" fill=\"#7a3b12\"/>\
        <circle cx=\"60\" cy=\"30\" r=\"20\" fill=\"#fff\"/><circle cx=\"840\" cy=\"30\" r=\"20\" fill=\"#fff\"/>";
    let post = "<rect x=\"10\" width=\"30\" height=\"400\" fill=\"#2f5d3a\"/>\
        <rect y=\"40\" width=\"50\" height=\"20\" fill=\"#7a3b12\"/>";
    vec![
        ("roof", svg(100, 100, roof)),
        ("wide", svg(900, 60, beam)),
        ("high", svg(50, 400, post)),
    ]
}

/// The settings with everything filled in.
pub fn filled(empty: SheetSettings, logo: &str) -> Result<SheetSettings, Box<dyn Error>> {
    let logos = logos();
    let logo = logos.iter().find(|(name, _)| *name == logo);
    let logo = logo.ok_or("there is no such logo")?;
    let change = |index: &str, date: &str, text: &str| Change {
        index: index.into(),
        date: date.into(),
        text: text.into(),
    };
    let own = |heading: &str, text: &str| [heading.to_owned(), text.to_owned()];
    Ok(SheetSettings {
        project: "Aufstockung und Dachgeschossausbau Mehrfamilienhaus Lindenallee".into(),
        data: ProjectText {
            name: "Aufstockung und Dachgeschossausbau Mehrfamilienhaus Lindenallee".into(),
            number: "2026-114".into(),
            client: "Baugemeinschaft Lindenallee, vertreten durch Familie Beispiel".into(),
            site: "Lindenallee 12, 99999 Musterstadt-Obermusterhausen".into(),
            parcel: "Gemarkung Musterstadt, Flur 3, Flurstück 120/4".into(),
            designer: "D. Entwurf, Architekturbüro Muster".into(),
            drawn_by: "A. Beispiel".into(),
            checked_by: "B. Muster".into(),
            remark: "Maße am Bau prüfen, Holzfeuchte höchstens 15 %".into(),
            own: vec![
                own("Statik", "Ingenieurbüro Tragwerk Muster"),
                own("Bauleitung", "C. Vorlage, Tel. 0000 1234"),
                own("Feuerwiderstand", "F30-B"),
                own("Nutzungsklasse", "1"),
                own("Schneelastzone", "2"),
                own("Windzone", "2, Binnenland"),
            ],
        },
        firm: Firm {
            name: "Zimmerei Holzwurm & Söhne GmbH".into(),
            address: vec![
                "Sägewerkstraße 7".into(),
                "99999 Musterstadt".into(),
                "Tel. 0000 56789".into(),
                "post@holzwurm.example".into(),
            ],
            logo: Some(Arc::new(Logo::read(logo.1.as_bytes())?)),
        },
        changes: vec![
            change(
                "C",
                "12.12.2026",
                "Gaube Nord 20 cm breiter, Wechsel versetzt",
            ),
            change("B", "03.12.2026", "Fenster im Bad entfällt"),
            change("A", "18.11.2026", "Erste Ausgabe für die Werkstatt"),
        ],
        punch: Punch::Left,
        ..empty
    })
}
