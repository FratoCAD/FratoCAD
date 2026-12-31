//! Works out the parts around the frame and where the layers of the wall end.

use frato_geom::{DVec2, DVec3, Frame, Region};

use crate::error::{Result, WindowError};
use crate::model::{BoxPlace, Host, Installation, Kind, LayerIs, SupportKind, Unit};
use crate::output::{Body, Cut, Member, Output, Reach, Role, rectangle};
use crate::sizes::{EPS, Fit, LEAST, Layout, fit_in};
use crate::unit;

/// Blocks closer to each other than this are one rail.
const BETWEEN_BLOCKS: f64 = 50.0;

pub(crate) const RIGHT: DVec3 = DVec3::X;
pub(crate) const OUT: DVec3 = DVec3::Y;
pub(crate) const UP: DVec3 = DVec3::Z;

/// Collects the parts.
#[derive(Default)]
pub(crate) struct Parts(pub Vec<Member>);

impl Parts {
    /// A piece with a rectangular section. `along` is the way it runs and `across` that of its width; its height
    /// grows to the third side.
    pub fn timber(
        &mut self,
        (key, role, material): (&str, Role, &str),
        (origin, along, across): (DVec3, DVec3, DVec3),
        [length, width, height]: [f64; 3],
        cut: Option<Cut>,
    ) -> Result<()> {
        if [length, width, height].iter().any(|size| *size < EPS) {
            return Ok(());
        }
        let body = Body::Timber {
            length,
            width,
            height,
            cut,
        };
        self.add((key, role, material), (origin, along, across), body)
    }

    pub fn board(
        &mut self,
        what: (&str, Role, &str),
        place: (DVec3, DVec3, DVec3),
        (outline, holes): (Vec<DVec2>, Vec<Vec<DVec2>>),
        thickness: f64,
    ) -> Result<()> {
        let outline = Region::new(outline, holes).map_err(|_| WindowError::Unsolved)?;
        self.add(what, place, Body::Board { outline, thickness })
    }

    fn add(
        &mut self,
        (key, role, material): (&str, Role, &str),
        (origin, x, y): (DVec3, DVec3, DVec3),
        body: Body,
    ) -> Result<()> {
        self.0.push(Member {
            key: key.to_owned(),
            role,
            frame: Frame::new(origin, x, y).map_err(|_| WindowError::Unsolved)?,
            body,
            material: material.to_owned(),
        });
        Ok(())
    }
}

/// The window in the opening of the host. The gaps are those that the frame leaves there, whatever the rules say about
/// sides and top.
pub fn build(unit: &Unit, rules: &Installation, host: &Host) -> Result<Output> {
    let layout = Layout::new(unit, rules, host)?;
    let fit = fit_in(&layout, unit, rules, host)?;
    let job = Job {
        unit,
        rules,
        host,
        layout,
        fit,
    };
    let ends = job.ends();
    let mut parts = Parts::default();
    let symbols = unit::draw(unit, (fit.sides, fit.bottom, layout.outer), &mut parts)?;
    job.shutter(&ends, &mut parts)?;
    job.fixing(&mut parts)?;
    job.outside(&ends, &mut parts)?;
    job.inside(&mut parts)?;
    Ok(Output {
        members: parts.0,
        ends,
        symbols,
    })
}

struct Job<'a> {
    unit: &'a Unit,
    rules: &'a Installation,
    host: &'a Host,
    layout: Layout,
    fit: Fit,
}

impl Job<'_> {
    /// The upper edge of the frame.
    fn frame_top(&self) -> f64 {
        self.fit.bottom + self.unit.height
    }

    /// How far the boards of the inner or outer reveal reach over the frame. Between the studs there has to be
    /// room for them.
    fn cover(&self, cover: f64, board: f64, is_between_studs: bool) -> f64 {
        if board > 0.0 && is_between_studs {
            cover.max(board - self.fit.sides.min(self.fit.top))
        } else {
            cover
        }
    }

    fn outer_cover(&self) -> f64 {
        let is_between_studs = self.layout.outer < self.layout.studs.1 - EPS;
        self.cover(
            self.rules.outside.cover,
            self.layout.outer_board,
            is_between_studs,
        )
    }

    /// At the sides and at the top, where the boards go under a box on the frame.
    fn inner_covers(&self) -> (f64, f64) {
        let layout = &self.layout;
        let cover = self.cover(self.rules.inside.cover, layout.inner_board, true);
        let is_under_box = layout.shutter.is_some_and(|room| {
            room.place == BoxPlace::OverFrame && room.inner < layout.inner - EPS
        });
        let top = if is_under_box {
            cover.max(layout.inner_board)
        } else {
            cover
        };
        (cover, top)
    }

    /// Where every layer of the wall ends.
    fn ends(&self) -> Vec<Reach> {
        let layout = &self.layout;
        let studs = self.host.layers.iter().position(|l| l.is == LayerIs::Studs);
        let mut from = 0.0;
        let depths = self.host.layers.iter().map(|layer| {
            let near = from;
            from += layer.thickness;
            (near, from)
        });
        let depths: Vec<(f64, f64)> = depths.collect();
        // From the first battens on, seen from the studs, it is the facade or the lining.
        let is_battens = |index: &usize| {
            let layer = self.host.layers.get(*index);
            layer.is_some_and(|layer| layer.is == LayerIs::Battens)
        };
        depths
            .iter()
            .enumerate()
            .map(|(index, depth)| match studs {
                Some(studs) if index > studs => {
                    let mut up_to = studs + 1..=index;
                    self.outer_end(*depth, up_to.any(|index| is_battens(&index)))
                }
                Some(studs) if index < studs && depth.1 <= layout.studs.0 + EPS => {
                    self.inner_end(*depth, (index..studs).any(|index| is_battens(&index)))
                }
                _ => Reach::default(),
            })
            .collect()
    }

    /// How far something reaches into the opening that covers the frame by so much at the sides, below and at the
    /// top.
    fn covering(&self, sides: f64, bottom: f64, top: f64) -> Reach {
        Reach {
            left: self.fit.sides + sides,
            right: self.fit.sides + sides,
            bottom: self.fit.bottom + bottom,
            top: self.fit.top + self.layout.box_height() + top,
        }
    }

    fn outer_end(&self, (near, far): (f64, f64), is_facade: bool) -> Reach {
        let (layout, rules) = (&self.layout, &self.rules.outside);
        let is_door = self.unit.kind == Kind::Door;
        let below = |reach: f64| if is_door { 0.0 } else { reach };
        if near < layout.studs.1 + layout.surround - EPS {
            let back = -self.rules.surround.width;
            return Reach {
                left: back,
                right: back,
                bottom: below(back),
                top: back,
            };
        }
        if near < layout.outer - EPS {
            return Reach::default();
        }
        let cover = self.outer_cover();
        let has_board = layout.outer_board > 0.0;
        let behind_board = cover - layout.outer_board;
        let own = if is_facade {
            rules.facade
        } else {
            rules.sheets
        };
        let covers = match own {
            Some(own) if has_board => Some(own.min(behind_board)),
            Some(own) => Some(own),
            None if has_board => Some(behind_board),
            None => layout.is_covered().then_some(cover),
        };
        let mut reach = covers.map_or_else(Reach::default, |c| self.covering(c, c, c));
        if let Some(room) = layout.shutter
            && room.place == BoxPlace::BeforeLintel
        {
            reach.top = if near < room.outer - EPS {
                self.fit.top + cover - room.height
            } else {
                self.fit.top + covers.unwrap_or(cover)
            };
        }
        reach.bottom = match () {
            () if is_door || layout.wedge => 0.0,
            () if layout.outer_sill > 0.0 => self.fit.bottom - layout.drop(far),
            () => reach.bottom,
        };
        reach
    }

    fn inner_end(&self, (_, far): (f64, f64), is_lining: bool) -> Reach {
        let (layout, rules) = (&self.layout, &self.rules.inside);
        if far > layout.inner + EPS {
            return Reach::default();
        }
        let has_board = layout.inner_board > 0.0;
        let (sides, top) = self.inner_covers();
        let (sides, top) = (sides - layout.inner_board, top - layout.inner_board);
        let own = if is_lining {
            rules.lining
        } else {
            rules.sheets
        };
        let mut reach = match own {
            Some(own) if has_board => self.covering(own.min(sides), own, own.min(top)),
            Some(own) => self.covering(own, own, own),
            None if has_board => self.covering(sides, -self.fit.bottom, top),
            None => Reach::default(),
        };
        if self.unit.kind == Kind::Door {
            reach.bottom = 0.0;
        } else if layout.inner_sill > 0.0 {
            reach.bottom = self.fit.bottom - layout.inner_sill;
        }
        reach
    }

    /// Where the outer sill ends beside the layers: at their ends, and never in the studs.
    fn sill_end(&self, ends: &[Reach]) -> f64 {
        let layout = &self.layout;
        if layout.outer_board > 0.0 {
            return self.fit.sides + self.outer_cover() - layout.outer_board;
        }
        let studs = self.host.layers.iter().position(|l| l.is == LayerIs::Studs);
        let outer = ends
            .iter()
            .skip(studs.map_or(ends.len(), |index| index + 1));
        outer.map(|reach| reach.left).fold(0.0, f64::max)
    }

    fn shutter(&self, ends: &[Reach], parts: &mut Parts) -> Result<()> {
        let Some(room) = self.layout.shutter else {
            return Ok(());
        };
        let (from, bottom) = match room.place {
            BoxPlace::OverFrame => (self.fit.sides, self.frame_top()),
            BoxPlace::BeforeLintel => (self.sill_end(ends), self.frame_top() - self.outer_cover()),
        };
        parts.timber(
            ("box", Role::ShutterBox, ""),
            (DVec3::new(from, room.inner, bottom), RIGHT, OUT),
            [
                self.host.width - 2.0 * from,
                room.outer - room.inner,
                room.height,
            ],
            None,
        )
    }

    /// What carries the frame.
    fn fixing(&self, parts: &mut Parts) -> Result<()> {
        let (layout, support) = (&self.layout, &self.rules.support);
        let below = self.fit.bottom;
        let has_sill = layout.outer_sill > 0.0;
        let behind_sill = if has_sill {
            self.rules.outside.tuck
        } else {
            0.0
        };
        // On the timber below or on the surround.
        let from = layout.inner.max(layout.studs.0);
        let to = (layout.outer - behind_sill).min(layout.studs.1 + layout.surround);
        let deep = to - from;
        // The end of a sloping sill leans in at its lower side. A measure in steps of 5 leaves it that room.
        let deep = if has_sill {
            let lean = layout.outer_sill * self.rules.outside.slope.sin();
            ((deep - lean) / 5.0 + EPS).floor() * 5.0
        } else {
            deep
        };
        if below >= LEAST - EPS && deep >= LEAST && support.kind != SupportKind::None {
            let (left, width) = (self.fit.sides, self.unit.width);
            let length = support.length;
            let count = usize::from(self.unit.leaves_across()) + 1;
            let room = width - count as f64 * length;
            let is_rail =
                support.kind == SupportKind::Rail || room < (count - 1) as f64 * BETWEEN_BLOCKS;
            let (count, length) = if is_rail { (1, width) } else { (count, length) };
            for index in 0..count {
                let share = index as f64 / (count.max(2) - 1) as f64;
                let at = left + share * (width - length);
                parts.timber(
                    (
                        &format!("support{}", index + 1),
                        Role::Support,
                        &support.material,
                    ),
                    (DVec3::new(at, from, 0.0), RIGHT, OUT),
                    [length, deep, below],
                    None,
                )?;
            }
        }
        if layout.surround > 0.0 {
            let (wide, high) = (self.host.width, self.host.height);
            let (broad, deep) = (self.rules.surround.width, layout.surround);
            let mut lying = |key: &str, height: f64| {
                parts.timber(
                    (key, Role::Surround, &self.rules.surround.material),
                    (DVec3::new(-broad, layout.studs.1, height), RIGHT, OUT),
                    [wide + 2.0 * broad, deep, broad],
                    None,
                )
            };
            lying("surround/top", high)?;
            if self.unit.kind == Kind::Window {
                lying("surround/bottom", -broad)?;
            }
            for (key, right) in [("surround/left", 0.0), ("surround/right", wide + broad)] {
                parts.timber(
                    (key, Role::Surround, &self.rules.surround.material),
                    (DVec3::new(right, layout.studs.1, 0.0), UP, OUT),
                    [high, deep, broad],
                    None,
                )?;
            }
        }
        Ok(())
    }

    fn outside(&self, ends: &[Reach], parts: &mut Parts) -> Result<()> {
        let (layout, rules) = (&self.layout, &self.rules.outside);
        let wide = self.host.width;
        let deep = layout.face - layout.outer;
        // Away from the lower side of the sill, seen in the wall.
        let (sin, cos) = rules.slope.sin_cos();
        if layout.outer_sill > 0.0 {
            let end = self.sill_end(ends);
            let length = wide - 2.0 * end;
            let back = DVec3::new(end, layout.outer - rules.tuck, self.fit.bottom);
            let run = (rules.tuck + deep + rules.overhang) / cos;
            parts.board(
                ("outside/sill", Role::OuterSill, &rules.sill_material),
                (
                    back - DVec3::new(0.0, sin, cos) * layout.outer_sill,
                    RIGHT,
                    DVec3::new(0.0, cos, -sin),
                ),
                (rectangle(DVec2::ZERO, DVec2::new(length, run)), Vec::new()),
                layout.outer_sill,
            )?;
            if layout.wedge {
                let height = self.fit.bottom - layout.drop(layout.outer);
                let cut = Cut {
                    point: DVec3::new(0.0, 0.0, height),
                    normal: DVec3::new(0.0, sin, cos),
                };
                parts.timber(
                    ("outside/wedge", Role::Wedge, &rules.wedge_material),
                    (DVec3::new(end, layout.outer, 0.0), RIGHT, OUT),
                    [length, deep, height],
                    (rules.slope > EPS).then_some(cut),
                )?;
            }
        }
        let board = layout.outer_board;
        if board <= 0.0 {
            return Ok(());
        }
        let cover = self.outer_cover();
        let top = self.frame_top() - cover;
        let has_sill = layout.outer_sill > 0.0;
        let foot = if has_sill {
            self.fit.bottom - layout.slope_at(layout.face) + rules.clear
        } else {
            0.0
        };
        let cut = Cut {
            point: DVec3::new(0.0, deep, 0.0),
            normal: DVec3::new(-cos, -sin, 0.0),
        };
        let edge = self.fit.sides + cover;
        for (key, right) in [
            ("outside/left", edge),
            ("outside/right", wide - edge + board),
        ] {
            parts.timber(
                (key, Role::OuterReveal, &rules.reveal_material),
                (DVec3::new(right, layout.outer, foot), UP, OUT),
                [top - foot, deep, board],
                (has_sill && rules.slope > EPS).then_some(cut),
            )?;
        }
        // In front of a box before the lintel, if there is room.
        let from = match layout.shutter {
            Some(room) if room.place == BoxPlace::BeforeLintel => room.outer,
            _ => layout.outer,
        };
        if layout.face - from >= LEAST - EPS {
            let end = edge - board;
            parts.timber(
                ("outside/top", Role::OuterReveal, &rules.reveal_material),
                (DVec3::new(end, from, top), RIGHT, OUT),
                [wide - 2.0 * end, layout.face - from, board],
                None,
            )?;
        }
        Ok(())
    }

    fn inside(&self, parts: &mut Parts) -> Result<()> {
        let (layout, rules) = (&self.layout, &self.rules.inside);
        let (wide, deep) = (self.host.width, layout.inner);
        let (cover, cover_top) = self.inner_covers();
        let (board, sill) = (layout.inner_board, layout.inner_sill);
        let edge = self.fit.sides + cover;
        let end = if board > 0.0 { edge - board } else { 0.0 };
        if sill > 0.0 {
            let (length, ears, out) = (wide - 2.0 * end, rules.ears, rules.overhang);
            // In front of the wall it is longer.
            let outline = if ears < EPS || out < EPS || deep < EPS {
                rectangle(DVec2::new(0.0, -out), DVec2::new(length, deep))
            } else {
                vec![
                    DVec2::new(-ears, -out),
                    DVec2::new(length + ears, -out),
                    DVec2::new(length + ears, 0.0),
                    DVec2::new(length, 0.0),
                    DVec2::new(length, deep),
                    DVec2::new(0.0, deep),
                    DVec2::ZERO,
                    DVec2::new(-ears, 0.0),
                ]
            };
            parts.board(
                ("inside/sill", Role::InnerSill, &rules.sill_material),
                (DVec3::new(end, 0.0, self.fit.bottom - sill), RIGHT, OUT),
                (outline, Vec::new()),
                sill,
            )?;
        }
        if board <= 0.0 {
            return Ok(());
        }
        let top = self.frame_top() - cover_top;
        let foot = if sill > 0.0 { self.fit.bottom } else { 0.0 };
        for (key, right) in [("inside/left", edge), ("inside/right", wide - edge + board)] {
            parts.timber(
                (key, Role::InnerReveal, &rules.reveal_material),
                (DVec3::new(right, 0.0, foot), UP, OUT),
                [top - foot, deep, board],
                None,
            )?;
        }
        parts.timber(
            ("inside/top", Role::InnerReveal, &rules.reveal_material),
            (DVec3::new(end, 0.0, top), RIGHT, OUT),
            [wide - 2.0 * end, deep, board],
            None,
        )
    }
}
