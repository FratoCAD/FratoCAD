//! A survey is command input, not a second source of geometry in a drawing.
use frato_command::{CommandError, Message, Outcome};
use frato_geom::{DVec2, DVec3};
use serde_json::json;

use crate::floor_plan::{FloorPlan, Level, Slope, Surface};
use crate::params::{Args, bad};
use crate::rooms::{WallKey, rooms_of};
use crate::session::Session;
use crate::walls::walls_of;

enum Readings {
    Corners(Vec<f64>),
    Points(Vec<DVec3>),
}

pub(crate) struct Survey {
    readings: Readings,
    room: bool,
    face: &'static str,
}

fn no_plane() -> CommandError {
    bad(
        "points",
        "These points lie in one line, they do not say how the floor slopes.",
        "Diese Punkte liegen auf einer Linie, daraus ergibt sich kein Gefälle.",
    )
}

fn at_corners(ring: &[DVec2], heights: &[f64]) -> Result<Vec<DVec3>, CommandError> {
    let (n, m) = (ring.len(), heights.len());
    if m != 1 && n != m {
        return Err(bad(
            "heights",
            format!(
                "The floor has {n} corners, {m} heights are given. Give one for each corner, or three points."
            ),
            format!(
                "Die Decke hat {n} Ecken, angegeben sind {m} Höhen. Gib für jede Ecke eine an oder drei Punkte."
            ),
        ));
    }
    Ok(ring
        .iter()
        .zip(heights.iter().cycle())
        .map(|(p, h)| p.extend(*h))
        .collect())
}

fn room_points(session: &Session, n: usize, heights: &[f64]) -> Result<Vec<DVec3>, CommandError> {
    let doc = session.history.state();
    let rooms = rooms_of(doc, false);
    let absent = || {
        bad(
            "room",
            "Choose one closed room with a single outline.",
            "Wähle einen geschlossenen Raum mit einem Umriss.",
        )
    };
    let room = rooms.room(n).ok_or_else(absent)?;
    let mut rings = room.outline.rings();
    if rings.len() != 1 {
        return Err(absent());
    }
    let mut ring = rings.pop().ok_or_else(absent)?;
    let plans = doc.constructions.plans();
    let wall = walls_of(&plans)
        .filter(|w| room.walls.contains(&WallKey::Wall(w.id.0)))
        .min_by_key(|w| w.id)
        .ok_or_else(absent)?;
    let nearest = ring.iter().enumerate().min_by(|(_, a), (_, b)| {
        a.distance_squared(wall.start)
            .total_cmp(&b.distance_squared(wall.start))
    });
    let first = nearest.map(|(i, _)| i).ok_or_else(absent)?;
    ring.rotate_left(first);
    if let (Some(b), Some(d)) = (ring.get(1), ring.last())
        && d.distance_squared(wall.end) < b.distance_squared(wall.end)
    {
        ring.reverse();
        ring.rotate_right(1);
    }
    let bottom = session
        .measured([room])
        .first()
        .map_or(room.foot, |m| m.bottom);
    let lower = crate::rooms::lower_plane(&plans, &room.outline, bottom);
    let mut points = at_corners(&ring, heights)?;
    for p in &mut points {
        let rise = lower.map_or(0.0, |s| (p.truncate() - s.at).dot(s.by));
        p.z += bottom + rise;
    }
    Ok(points)
}

impl Survey {
    pub fn given(session: &Session, args: &Args) -> Result<Option<Self>, CommandError> {
        let room = args.count("room");
        let face =
            args.choice("measure")
                .unwrap_or(if room.is_some() { "ceiling" } else { "bottom" });
        let readings = match (args.text("heights"), args.points("points"), room) {
            (None, None, None) => return Ok(None),
            (None, Some(points), None) => Readings::Points(points.to_vec()),
            (Some(text), None, room) => {
                let values = text
                    .split(|c: char| c == ';' || c.is_whitespace())
                    .filter(|s| !s.is_empty());
                let heights = values
                    .map(|s| {
                        crate::wall_layers::number(s)
                            .filter(|v| v.abs() <= 1e9)
                            .ok_or_else(|| {
                                bad(
                                    "heights",
                                    "Give heights in mm, separated by semicolons.",
                                    "Gib Höhen in mm mit Semikolon dazwischen an.",
                                )
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                match room {
                    Some(n) => Readings::Points(room_points(session, n, &heights)?),
                    None => Readings::Corners(heights),
                }
            }
            _ => {
                return Err(bad(
                    "heights",
                    "Give corner heights (optionally in a room) or measured points.",
                    "Gib Eckhöhen (auch im Raum) oder Messpunkte an.",
                ));
            }
        };
        if args.given("height") {
            return Err(bad(
                "height",
                "Give one height or a survey, not both.",
                "Gib eine Höhe oder das Aufmaß an, nicht beides.",
            ));
        }
        Ok(Some(Self {
            readings,
            face,
            room: room.is_some(),
        }))
    }

    pub fn apply(
        &self,
        floor: &mut FloorPlan,
        outline: Option<&[DVec3]>,
    ) -> Result<Report, CommandError> {
        let points = match &self.readings {
            Readings::Corners(heights) => {
                let ring = outline.map(crate::roofs::drawn_corners);
                at_corners(ring.as_deref().unwrap_or(&floor.corners), heights)?
            }
            Readings::Points(points) => points.clone(),
        };
        let (at, by) = plane(&points)?;
        let slope = 100.0 * by.length();
        if slope > 5.0 + 1e-10 {
            let percent = format!("{slope:.1}");
            let de = percent.replace('.', ",");
            return Err(bad(
                "heights",
                format!(
                    "The floor would slope by {percent} %. Up to 5 % it counts as a floor out of level; more is a roof or a wrong measure."
                ),
                format!(
                    "Die Decke hätte {de} % Gefälle. Bis 5 % gilt sie als schiefe Decke; mehr ist ein Dach oder ein falsches Maß."
                ),
            ));
        }
        floor.slope = (by != DVec2::ZERO).then_some(Slope {
            at: at.truncate(),
            by,
        });
        floor.level = match self.face {
            "top" => Level::Top(at.z),
            "ceiling" => Level::Bottom(
                at.z + floor.factor() * floor.below.iter().map(|l| l.thickness).sum::<f64>(),
            ),
            _ => Level::Bottom(at.z),
        };
        let face = match self.face {
            "top" => Surface::Joists,
            "ceiling" => Surface::Ceiling,
            _ => Surface::Bottom,
        };
        let heights: Vec<_> = points
            .iter()
            .map(|p| floor.height_at(face, p.truncate()))
            .collect();
        let off = points.iter().zip(&heights).map(|(p, z)| p.z - z).collect();
        // The readings may all lie well inside the measured face.
        let [low, high] = floor.heights(face);
        Ok(Report {
            range: (low, high),
            heights,
            off,
            slope,
            corners: matches!(self.readings, Readings::Corners(_)) || self.room,
            number: floor.number,
            face: self.face,
        })
    }
}

// Centring before forming the normal equations matters for survey coordinates
// far from the origin. Solve for vertical errors, not normal distances.
fn plane(points: &[DVec3]) -> Result<(DVec3, DVec2), CommandError> {
    if points.len() < 3 {
        return Err(no_plane());
    }
    let a = points.first().copied().ok_or_else(no_plane)?;
    let mean = points.iter().map(|p| *p - a).sum::<DVec3>() / points.len() as f64;
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let d = (*p - a) - mean;
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
        xz += d.x * d.z;
        yz += d.y * d.z;
    }
    let det = xx * yy - xy * xy;
    if !det.is_finite() || det <= 1e-14 * (xx + yy).powi(2) {
        return Err(no_plane());
    }
    let by = DVec2::new(yy * xz - xy * yz, xx * yz - xy * xz) / det;
    let z = a.z + mean.z - by.dot(mean.truncate());
    if !by.is_finite() || !z.is_finite() {
        return Err(no_plane());
    }
    Ok((a.truncate().extend(z), by))
}

pub(crate) struct Report {
    range: (f64, f64),
    heights: Vec<f64>,
    off: Vec<f64>,
    slope: f64,
    corners: bool,
    number: u32,
    face: &'static str,
}

impl Report {
    pub fn say(self, answer: &mut Outcome) {
        let Some(map) = answer.value.as_object_mut() else {
            return;
        };
        map.insert("heights".into(), json!(self.heights));
        map.insert("off".into(), json!(self.off));
        map.insert("slope".into(), json!(self.slope));
        let (low, high) = self.range;
        let Some((i, d)) = self
            .off
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        else {
            return;
        };
        let (n, k, off) = (self.number, i + 1, d.abs());
        let (en, de) = match self.face {
            "ceiling" => ("Its finished ceiling", "Ihre fertige Decke"),
            "top" => ("The top of its joists", "Die Oberkante ihrer Balken"),
            _ => ("Its underside", "Ihre Unterkante"),
        };
        let (place, ort) = if self.corners {
            ("corner", "Ecke")
        } else {
            ("point", "Messstelle")
        };
        let slope = self.slope;
        if slope < 0.05 {
            let [lo, hi] = [low, high].map(|z| format!("{z:.1}").replace('.', ","));
            let (en, de) = if slope == 0.0 {
                (
                    format!("Floor {n} is level. {en} is at {low:.1}."),
                    format!("Decke {n} liegt waagerecht. {de} liegt auf {lo}."),
                )
            } else {
                (
                    format!(
                        "Floor {n} slopes by less than 0.05 %. {en} lies between {low:.1} and {high:.1}."
                    ),
                    format!(
                        "Decke {n} hat weniger als 0,05 % Gefälle. {de} liegt zwischen {lo} und {hi}."
                    ),
                )
            };
            let mut note = Message::new(en, de);
            if off >= 0.05 {
                note.en += &format!(" The largest deviation is {off:.1} at {place} {k}.");
                let delta = format!("{off:.1}").replace('.', ",");
                note.de += &format!(" Die größte Abweichung ist {delta} an {ort} {k}.");
            }
            answer.notes.push(note);
            return;
        }
        let percent = format!("{slope:.1}").replace('.', ",");
        let delta = format!("{off:.1}").replace('.', ",");
        answer.notes.push(Message::new(
            format!("Floor {n} slopes by {slope:.1} %. {en} lies between {low:.0} and {high:.0}. The measured heights are off this plane by {off:.1} at most, at {place} {k}."),
            format!("Decke {n} hat {percent} % Gefälle. {de} liegt zwischen {low:.0} und {high:.0}. Die gemessenen Höhen weichen höchstens {delta} von dieser Ebene ab, an {ort} {k}.")));
    }
}
