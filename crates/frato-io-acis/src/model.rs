use std::collections::HashSet;

use frato_command::Message;
use frato_geom::Brep;

use crate::Result;
use crate::body::read_body;
use crate::stream::{Header, Stream};

/// Everything in a stream.
#[derive(Debug, Clone, PartialEq)]
pub struct AcisModel {
    /// Millimetres for one unit of the stream; the bodies are already converted.
    pub scale: f64,
    /// Points closer than this are the same, in millimetres.
    pub tolerance: f64,
    /// In the order of the stream.
    pub bodies: Vec<AcisBody>,
    /// What concerns the stream as a whole.
    pub notes: Vec<Message>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AcisBody {
    /// The number of the element in the database of the cadwork file.
    pub id: Option<i64>,
    /// Red, green and blue from 0 to 1.
    pub colour: Option<[f64; 3]>,
    /// In millimetres, at its place in the model. A closed boundary is a solid, an open one a
    /// surface such as a text, and one without faces has only lines ([`Brep::wires`]) or is a single
    /// point (the only one in [`Brep::vertices`]).
    pub brep: Brep,
    /// What could not be read. Empty if the body is complete.
    pub notes: Vec<Message>,
}

/// Reads a stream. A damaged body gets a note and does not stop the others.
pub fn read(bytes: &[u8]) -> Result<AcisModel> {
    let stream = Stream::new(bytes)?;
    let scale = millimetres(&stream.header);
    let tolerance = match stream.header.tolerance * scale {
        stated if stated > 0.0 => stated,
        _ => 1e-3,
    };
    let mut bodies = Vec::with_capacity(stream.segments.len());
    for (index, segment) in stream.segments.iter().enumerate() {
        let before = bodies.len();
        let mut seen = HashSet::new();
        let records = (0u32..).zip(&segment.records);
        let found = records.filter(|(_, record)| record.base == b"body");
        bodies.extend(
            found.map(|(record, _)| {
                read_body(&stream, (index, record), &mut seen, scale, tolerance)
            }),
        );
        if bodies.len() == before && segment.damaged {
            bodies.push(AcisBody {
                notes: vec![Message::new(
                    "The body cannot be read, its data is damaged.",
                    "Der Körper ist nicht lesbar, seine Daten sind beschädigt.",
                )],
                ..AcisBody::default()
            });
        }
    }
    let announced = usize::try_from(stream.header.bodies).unwrap_or(usize::MAX);
    let mut notes = Vec::new();
    if let Some(missing @ 1..) = announced.checked_sub(bodies.len()) {
        notes.push(Message::new(
            format!("The data is incomplete: {missing} of {announced} bodies are missing."),
            format!("Die Daten sind unvollständig: {missing} von {announced} Körpern fehlen."),
        ));
    }
    Ok(AcisModel {
        scale,
        tolerance,
        bodies,
        notes,
    })
}

/// The header states millimetres per unit. cadwork writes 1 there, but its numbers are metres.
fn millimetres(header: &Header) -> f64 {
    match header.scale {
        1.0 if header.product == "cadwork" => 1000.0,
        stated if stated > 0.0 => stated,
        _ => 1.0,
    }
}
