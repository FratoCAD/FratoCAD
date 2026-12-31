//! Explicit tie rules. Count on the unchanged spread, but join to finished pieces.
use super::{
    Builder, CutReason, DVec2, DVec3, End, Face, Frame, Key, Link, Note, Plane, Result, Role,
    RoofError, Stick, StickCut, What,
};
use crate::spread::Spread;
use crate::{CollarTies, Hand, TieHeight, TieKind, TieLayout, TieSite};

pub(super) struct Station {
    key: Key,
    number: usize,
    place: (usize, usize),
    sides: [usize; 2],
    apex: DVec3,
    direction: DVec2,
    room: f64,
}

fn omitted(key: Key, station: usize, en: impl Into<String>, de: impl Into<String>) -> Note {
    Note::TieOmitted {
        first: key.side.0,
        second: key.other.unwrap_or(key.side).0,
        station,
        en: en.into(),
        de: de.into(),
    }
}

impl Builder<'_> {
    pub(super) fn count_stations(&mut self, group: usize, spread: &Spread) -> Result<()> {
        let Some(CollarTies {
            layout: TieLayout::New(kind),
            ..
        }) = self.rules.collar_ties
        else {
            return Ok(());
        };
        for (_, ridge, a, b) in self.level_ridges() {
            if !spread.surfaces.contains(&a) || !spread.surfaces.contains(&b) {
                continue;
            }
            let dir = spread.dir;
            let [from, to] = [ridge.start, ridge.end].map(|p| dir.dot(p.truncate()));
            let (low, high) = (from.min(to), from.max(to));
            // A hip ends the ridge, not the roof below it. The finished
            // hip and jack rafters still take precedence over a tie.
            let is_hip = |node| {
                self.roof.lines.iter().any(|line| {
                    matches!(line.kind, super::LineKind::Hip | super::LineKind::RidgeHip)
                        && super::ends_at(line, node)
                })
            };
            let limits = [(ridge.start, from), (ridge.end, to)]
                .map(|(node, at)| (!is_hip(node)).then_some(at));
            let (a, b) = if self.surface(a)?.uphill.dot(dir.perp()) > 0.0 {
                (a, b)
            } else {
                (b, a)
            };
            let common = spread
                .places_on(a)
                .filter(|p| p.at >= low - 0.01 && p.at <= high + 0.01);
            for (index, p) in common.enumerate() {
                let number = index + 1;
                if !number.is_multiple_of(kind.every()) {
                    continue;
                }
                let key = self.key(What::CollarTie(p.row), a, Some(b))?;
                let apex = ridge.start + dir.extend(0.0) * (p.at - from);
                self.stations.push(Station {
                    key,
                    number,
                    place: (group, p.number),
                    sides: [a, b],
                    apex,
                    direction: dir,
                    room: limits
                        .iter()
                        .flatten()
                        .map(|limit| (p.at - limit).abs())
                        .fold(f64::INFINITY, f64::min),
                });
            }
        }
        Ok(())
    }

    fn middle(&self, side: usize) -> impl Iterator<Item = &super::Purlin> {
        self.purlins.iter().filter(move |p| {
            self.sticks
                .get(p.stick)
                .is_some_and(|s| matches!(s.key.what, What::MiddlePurlin(_)))
                && p.carries.iter().any(|c| c.surface == side)
        })
    }

    fn level(&self, [a, b]: [usize; 2], height: TieHeight) -> Result<f64> {
        if let TieHeight::Fixed(z) = height {
            return Ok(z);
        }
        self.middle(a)
            .flat_map(|p| {
                self.middle(b).filter_map(move |q| {
                    ((p.top - q.top).abs() <= 0.01 + 1e-8).then_some(p.top.max(q.top))
                })
            })
            .min_by(f64::total_cmp)
            .ok_or(RoofError::TieSupport)
    }

    pub(super) fn frame_stations(&mut self, ties: CollarTies, kind: TieKind) -> Result<()> {
        if ties.height == TieHeight::Purlin {
            let ridges = self.level_ridges();
            let mut levels = ridges
                .iter()
                .filter_map(|(_, _, a, b)| self.level([*a, *b], ties.height).ok());
            let first = levels.next().ok_or(RoofError::TieSupport)?;
            self.tie_level = levels.all(|z| (z - first).abs() <= 0.01).then_some(first);
        }
        for station in std::mem::take(&mut self.stations) {
            let z = self.level(station.sides, ties.height)?;
            let (boards, axes) = self.boards(&station, ties, kind, z)?;
            let outcome = self.can_stand(&station, ties, kind, z, &boards, &axes)?;
            match outcome {
                Err(note) => self.notes.push(note),
                Ok(hosts) => {
                    let mut keys = Vec::new();
                    for board in boards {
                        let index = self.add(board)?;
                        self.ties.push(index);
                        keys.push(self.stick(index)?.key);
                        if matches!(kind, TieKind::Between { .. })
                            && let Some(s) = self.sticks.get_mut(index)
                        {
                            for (cut, host) in s.cuts.iter_mut().zip(hosts) {
                                cut.link = Link::Side {
                                    host,
                                    face: Face::ZMin,
                                };
                            }
                        }
                    }
                    let [a, b] = hosts;
                    self.sites.push(TieSite {
                        key: station.key,
                        station: station.number,
                        boards: keys,
                        hosts: [self.stick(a)?.key, self.stick(b)?.key],
                        direction: station.direction.extend(0.0),
                        axes,
                    });
                }
            }
        }
        Ok(())
    }

    fn boards(
        &self,
        station: &Station,
        ties: CollarTies,
        kind: TieKind,
        z: f64,
    ) -> Result<(Vec<Stick>, [Vec<DVec3>; 2])> {
        let [a, b] = station.sides;
        let section = ties.section;
        let rafter = self.rules.rafter;
        let (setback, bolts, d) = match kind {
            TieKind::Pair {
                setback,
                bolts,
                diameter,
                ..
            } => (setback, bolts, diameter),
            TieKind::Between { .. } => (rafter.height, 0, 0.0),
        };
        let mut cuts = Vec::new();
        let mut axes = [Vec::new(), Vec::new()];
        let mut start = station.apex.truncate();
        for ((side, end), pins) in [(a, End::Start), (b, End::End)].into_iter().zip(&mut axes) {
            let slope = self.surface(side)?;
            let (sin, cos) = slope.pitch.sin_cos();
            let at = |t: f64, h: f64| {
                let away = ((station.apex.z - h) * cos - t) / sin;
                (station.apex.truncate() - slope.uphill * away).extend(h)
            };
            let foot = at(setback, z);
            if end == End::Start {
                start = foot.truncate();
            }
            cuts.push(StickCut {
                plane: Plane::new(foot, slope.normal())?,
                end,
                link: Link::None,
                reason: CutReason::Jack,
            });
            let centre = z + section.height / 2.0;
            for i in 0..bolts {
                let shift = if bolts == 1 {
                    0.0
                } else if i == 0 {
                    -2.5 * d
                } else {
                    2.5 * d
                };
                pins.push(at(rafter.height / 2.0, centre + shift));
            }
        }
        let dir = station.direction;
        let mut boards = Vec::new();
        let mut lay = |what, offset: f64| -> Result<()> {
            let origin = (start + dir * offset).extend(z);
            boards.push(Stick {
                key: Key {
                    what,
                    ..station.key
                },
                role: Role::CollarTie,
                section,
                surfaces: (a, Some(b)),
                frame: Frame::new(origin, dir.perp().extend(0.0), (-dir).extend(0.0))?,
                cuts: cuts.clone(),
            });
            Ok(())
        };
        match (kind, station.key.what) {
            (TieKind::Pair { .. }, What::CollarTie(row)) => {
                lay(What::PairedTie(row, Hand::Left), -rafter.width / 2.0)?;
                lay(
                    What::PairedTie(row, Hand::Right),
                    rafter.width / 2.0 + section.width,
                )?;
            }
            _ => lay(station.key.what, section.width / 2.0)?,
        }
        Ok((boards, axes))
    }

    fn can_stand(
        &self,
        station: &Station,
        ties: CollarTies,
        kind: TieKind,
        z: f64,
        boards: &[Stick],
        axes: &[Vec<DVec3>; 2],
    ) -> Result<std::result::Result<[usize; 2], Note>> {
        let skip = |en: &str, de: &str| Ok(Err(omitted(station.key, station.number, en, de)));
        let clearance = |actual: f64, needed: f64| {
            Ok(Err(omitted(
                station.key,
                station.number,
                format!("clearance {actual:.2} mm, need {needed:.2} mm"),
                format!("Abstand {actual:.2} mm, nötig {needed:.2} mm"),
            )))
        };
        let h = ties.section.height;
        let depth = self.rules.rafter.height;
        let reach = if boards.len() == 2 {
            self.rules.rafter.width / 2.0 + ties.section.width
        } else {
            ties.section.width / 2.0
        };
        if station.room + 1e-6 < reach {
            return skip("past verge", "über den Ortgang hinaus");
        }
        let mut top = 0.0;
        for side in station.sides {
            let pitch = self.surface(side)?.pitch;
            let t = match kind {
                TieKind::Between { .. } => depth,
                TieKind::Pair { setback, .. } => setback,
            };
            top += ((station.apex.z - z - h) * pitch.cos() - t) / pitch.sin();
        }
        if top + 1e-6 < h {
            return skip("too short at the top", "Oberkante zu kurz");
        }
        let plans = boards.iter().map(Stick::plan).collect::<Vec<_>>();
        for hole in &self.holes {
            if hole.blocks_tie(self.roof, depth, boards, &plans)? {
                return skip(&hole.id.to_string(), &hole.id.german());
            }
        }
        let mut hosts = [0; 2];
        for ((side, pins), host) in station.sides.into_iter().zip(axes).zip(&mut hosts) {
            let slope = self.surface(side)?;
            let up = slope.uphill;
            let apex = up.dot(station.apex.truncate());
            let (sin, cos) = slope.pitch.sin_cos();
            let at = |level: f64| apex - ((station.apex.z - level) * cos - depth * 0.5) / sin;
            let pieces = self
                .rafters
                .iter()
                .filter(|r| r.surface == side && r.spot.is_some_and(|s| s.place == station.place));
            let piece = pieces
                .filter_map(|r| self.sticks.get(r.stick).map(|s| (r, s)))
                .find(|(_, s)| {
                    [z, z + h].into_iter().all(|level| {
                        // Near the ridge the rafter may end before its centre plane
                        // reaches the top of an unbolted board. Its outer strip still bears.
                        let t = match kind {
                            TieKind::Pair {
                                bolts: 0, setback, ..
                            } => setback,
                            TieKind::Pair { .. } => depth / 2.0,
                            TieKind::Between { .. } => depth,
                        };
                        let point = (station.apex.truncate()
                            - up * (((station.apex.z - level) * cos - t) / sin))
                            .extend(level);
                        s.cuts
                            .iter()
                            .all(|cut| cut.plane.signed_distance(point) < 0.01)
                    })
                });
            let Some((r, rafter)) = piece else {
                let gap = self.holes.iter().find(|hole| {
                    let place = super::eaves_direction(slope).dot(station.apex.truncate());
                    hole.surface == side && place >= hole.room.0 && place <= hole.room.1
                });
                if let Some(hole) = gap {
                    return skip(&hole.id.to_string(), &hole.id.german());
                }
                return skip(
                    "missing rafter at this height",
                    "Sparren fehlt in dieser Höhe",
                );
            };
            *host = r.stick;
            if ties.height == TieHeight::Purlin
                && !plans.iter().all(|plan| {
                    self.middle(side).any(|p| {
                        (p.top - z).abs() <= 0.01 + 1e-8
                            && self
                                .sticks
                                .get(p.stick)
                                .is_some_and(|s| s.plan().shared(plan).is_some())
                    })
                })
            {
                return skip("missing bearing", "Auflager fehlt");
            }
            if let TieKind::Pair {
                diameter: d,
                setback,
                ..
            } = kind
            {
                for &pin in pins {
                    let mut edge = (pin.z - z).min(z + h - pin.z).min(depth / 2.0);
                    let mut end = (depth / 2.0 - setback) / sin;
                    // Distance along the grain to the actual end cuts of this piece.
                    for cut in &rafter.cuts {
                        let along = rafter.frame.x().dot(cut.plane.normal()).abs();
                        if along > 1e-8 {
                            end = end.min(-cut.plane.signed_distance(pin) / along);
                        }
                    }
                    // Nearest point of the seat or its heel, in the vertical section.
                    for p in &self.purlins {
                        for support in p.carries.iter().filter(|c| c.surface == side) {
                            let x = at(pin.z);
                            let dx = (support.at - x)
                                .max(x - support.at - support.width)
                                .max(0.0);
                            let dz = (pin.z - p.top).max(0.0);
                            if (slope.height_at(up * support.at) - p.top) * cos < depth
                                && self
                                    .sticks
                                    .get(p.stick)
                                    .is_some_and(|s| s.plan().shared(&rafter.plan()).is_some())
                            {
                                edge = edge.min(dx.hypot(dz));
                            }
                        }
                    }
                    if edge + 1e-6 < 4.0 * d {
                        return clearance(edge, 4.0 * d);
                    }
                    let needed = (7.0 * d).max(80.0);
                    if end + 1e-6 < needed {
                        return clearance(end, needed);
                    }
                }
            }
        }
        Ok(Ok(hosts))
    }

    /// The last abutment may take just one board, or the piece carrying it.
    pub(crate) fn finish_stations(&mut self, ranges: &mut [Option<(f64, f64)>]) -> Vec<TieSite> {
        if self.sites.is_empty() {
            return Vec::new();
        }
        let by_key: std::collections::HashMap<_, _> = self
            .sticks
            .iter()
            .enumerate()
            .map(|(i, s)| (s.key, i))
            .collect();
        let mut kept = Vec::new();
        for site in std::mem::take(&mut self.sites) {
            let present = |key: &Key| {
                by_key
                    .get(key)
                    .and_then(|i| ranges.get(*i))
                    .is_some_and(Option::is_some)
            };
            let missing = !site.boards.iter().chain(&site.hosts).all(present);
            let obstacle = site.boards.iter().find_map(|key| {
                let i = *by_key.get(key)?;
                let board = self.sticks.get(i)?;
                let range = (*ranges.get(i)?)?;
                self.sticks
                    .iter()
                    .zip(ranges.iter())
                    .find_map(|(other, r)| {
                        let span = (*r)?;
                        if site.boards.contains(&other.key) || site.hosts.contains(&other.key) {
                            return None;
                        }
                        // Unlike hip trimming, even a thin intrusion at a header matters.
                        (crate::stick::boxes_overlap((board, range), (other, span), 1e-5)
                            && board.overlaps_inside(other, 1e-5))
                        .then_some(other)
                    })
            });
            let reason = if missing {
                Some((
                    "abutting roof or missing support".to_owned(),
                    "Anbaudach oder fehlendes Auflager".to_owned(),
                ))
            } else {
                obstacle.map(|s| match s.key.what {
                    What::Opening(gap, _) | What::RafterAbove(_, gap) => {
                        (gap.to_string(), gap.german())
                    }
                    _ => (s.role.name().to_owned(), s.role.german().to_owned()),
                })
            };
            if let Some((en, de)) = reason {
                for key in &site.boards {
                    if let Some(r) = by_key.get(key).and_then(|i| ranges.get_mut(*i)) {
                        *r = None;
                    }
                }
                self.notes.push(omitted(site.key, site.station, en, de));
            } else {
                kept.push(site)
            }
        }
        kept
    }
}
