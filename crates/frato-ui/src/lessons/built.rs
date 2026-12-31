//! Walls, openings, floors, roofs and carports as the goal of a step: which of them is there, and what is still off.

use frato_command::{ConstructionView, Text};
use frato_geom::{DVec2, DVec3};
use serde_json::Value;

use super::data::Step;
use super::goal::{Found, Goal, Mend, Miss, NEAR, Put, Timber};

/// One thing that a step asks for.
#[derive(Debug, PartialEq)]
pub(crate) struct Built {
    /// `{front}` in a later line is its number.
    pub name: &'static str,
    pub kind: Kind,
    /// The first one that is off is told.
    pub values: &'static [Measure],
    /// Whatever lies on the wall comes along when it is put right.
    pub takes_along: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Wall,
    /// Windows and doors in walls.
    Opening,
    Floor,
    Roof,
    Carport,
}

impl Kind {
    /// What the session calls it, and the list in it that has one entry for each.
    fn place(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Wall => ("walls", Some("walls")),
            Self::Opening => ("walls", Some("openings")),
            Self::Floor => ("floor", None),
            Self::Roof => ("roof", None),
            Self::Carport => ("canopy", None),
        }
    }

    pub fn edits(self) -> &'static str {
        match self {
            Self::Wall => "wall.edit",
            Self::Opening => "wall.opening",
            Self::Floor => "floor.edit",
            Self::Roof => "roof.edit",
            Self::Carport => "canopy.edit",
        }
    }

    pub fn deletes(self) -> &'static str {
        match self {
            Self::Wall => "wall.delete",
            Self::Opening => "wall.opening",
            Self::Floor => "floor.delete",
            Self::Roof => "roof.delete",
            Self::Carport => "canopy.delete",
        }
    }

    fn too_many(self) -> Text {
        match self {
            Self::Wall => Text::new(
                "Wall {is} is too many, this lesson needs only {want} so far.",
                "Wand {is} ist zu viel, in dieser Übung sind es bis hier nur {want}.",
            ),
            Self::Opening => Text::new(
                "Opening {is} is too many, this lesson needs only {want} so far.",
                "Öffnung {is} ist zu viel, in dieser Übung sind es bis hier nur {want}.",
            ),
            Self::Floor => Text::new(
                "Floor {is} is too many, this lesson needs only {want}.",
                "Decke {is} ist zu viel, in dieser Übung brauchst du nur {want}.",
            ),
            Self::Roof => Text::new(
                "Roof {is} is too many, this lesson needs only {want}.",
                "Dach {is} ist zu viel, in dieser Übung brauchst du nur {want}.",
            ),
            Self::Carport => Text::new(
                "Carport {is} is too many, this lesson needs only {want}.",
                "Carport {is} ist zu viel, in dieser Übung brauchst du nur {want}.",
            ),
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Measure {
    /// The JSON pointer to it in what the session says about the thing.
    pub at: &'static str,
    pub want: Want,
    /// What it is before this step. As long as it is that, nobody has begun.
    pub was: Option<Want>,
    /// A later step asks for another value, so it counts only while somebody is at this one.
    pub changes: bool,
    /// The word for it in the command that changes the thing. Without one only deleting it helps.
    pub key: Option<&'static str>,
    pub says: Text,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Want {
    /// A length in millimetres.
    Length(f64),
    /// So many of something, exactly.
    Count(u32),
    /// In degrees. The session has radians.
    Angle(f64),
    Point([f64; 2]),
    /// The place at the foot of it, which has its height apart.
    Place([f64; 3]),
    Word(&'static str),
    /// So many are in the list there.
    Entries(u32),
    /// The corners reach along x and along y over walls whose lines are so far apart, on every side by as much. How much
    /// that is depends on the layers that somebody usually takes.
    Over([f64; 2]),
    /// The middle of the corners, or of a wall.
    Middle([f64; 2]),
    /// As high as the floor reaches. How thick it is depends on what somebody usually takes.
    OnFloor,
    /// The way from `start` to `end`, or `along` if the session says that. A wall is recognised by it.
    Way([f64; 2]),
    /// The number of the thing with this name.
    Of(&'static str),
    /// None of its timbers was deleted or moved by hand.
    Whole,
}

/// Floors and roofs take outline and height from the walls with this.
pub(super) const FROM_WALLS: &str = "from_walls";

/// Two walls with every layer that somebody may want.
const THICKEST: f64 = 1500.0;

/// What it is instead: nothing if it is as it should be.
type Differs = Option<Vec<f64>>;

fn point(value: &Value) -> Option<DVec2> {
    let [x, y] = [0, 1].map(|at| value.get(at).and_then(Value::as_f64));
    Some(DVec2::new(x?, y?))
}

/// The smallest and the largest corner of what is there: the outline of a floor or roof, the ends of a wall.
fn reach(thing: &Value, at: &str) -> Option<(DVec2, DVec2)> {
    let own = thing.pointer(at)?;
    let points: Vec<DVec2> = match own.as_array() {
        Some(corners) => corners.iter().filter_map(point).collect(),
        None => {
            let ends = ["start", "end"].into_iter();
            ends.filter_map(|name| point(own.get(name)?)).collect()
        }
    };
    let low = points.iter().copied().reduce(DVec2::min)?;
    Some((low, points.iter().copied().reduce(DVec2::max)?))
}

impl Want {
    fn differs(self, thing: &Value, at: &str, site: &Site<'_>, found: &Found) -> Differs {
        let own = thing.pointer(at);
        let number = own.and_then(Value::as_f64);
        let far = |is: DVec2, want: [f64; 2]| {
            ((is - DVec2::from(want)).abs().max_element() > NEAR).then(|| is.to_array().to_vec())
        };
        // What the session does not say is off as well.
        let unknown = Some(Vec::new());
        match self {
            Self::Length(want) => match number {
                Some(is) => ((is - want).abs() > NEAR).then(|| vec![is]),
                None => unknown,
            },
            Self::Count(want) => match number {
                Some(is) => ((is - f64::from(want)).abs() > 0.5).then(|| vec![is]),
                None => unknown,
            },
            Self::Angle(want) => match number.map(f64::to_degrees) {
                Some(is) => ((is - want).abs() > 0.1).then(|| vec![is]),
                None => unknown,
            },
            Self::Point(want) => match own.and_then(point) {
                Some(is) => far(is, want),
                None => unknown,
            },
            Self::Place([x, y, z]) => {
                let foot = thing.get("base").and_then(Value::as_f64);
                match own.and_then(point).zip(foot) {
                    // The height is only told where it is the matter.
                    Some((is, foot)) if (foot - z).abs() > NEAR => Some(vec![is.x, is.y, foot]),
                    Some((is, _)) => far(is, [x, y]),
                    None => unknown,
                }
            }
            Self::Word(want) => (own.and_then(Value::as_str) != Some(want)).then(Vec::new),
            Self::Entries(want) => match own.and_then(Value::as_array) {
                Some(all) if u32::try_from(all.len()) == Ok(want) => None,
                Some(all) => Some(vec![all.len() as f64]),
                None => unknown,
            },
            // A roof can be given its height in another way.
            Self::OnFloor => {
                let on_floor = |is: &f64| {
                    let top = site.floor_top();
                    top.is_some_and(|top| (is - top).abs() <= NEAR)
                };
                number.filter(|is| !on_floor(is)).map(|is| vec![is])
            }
            Self::Over(want) => match reach(thing, at) {
                Some((low, high)) => {
                    let over = high - low - DVec2::from(want);
                    let is_even = (over.x - over.y).abs() < NEAR;
                    let fits = is_even && (0.0..=THICKEST).contains(&over.x);
                    (!fits).then(|| (high - low).to_array().to_vec())
                }
                None => unknown,
            },
            Self::Middle(want) => match reach(thing, at) {
                Some((low, high)) => far((low + high) / 2.0, want),
                None => unknown,
            },
            Self::Way(want) => {
                let end = |name| thing.get(name).and_then(point);
                let way = end("end").zip(end("start"));
                let way = way.map(|(end, start)| end - start).or(end("along"));
                let way = way.and_then(DVec2::try_normalize);
                let runs = way.is_some_and(|way| way.dot(DVec2::from(want)) > 0.999_998);
                (!runs).then(Vec::new)
            }
            Self::Of(name) => {
                let of = found.get(name);
                let is_it = of.is_some() && own.and_then(Value::as_u64).as_ref() == of;
                (!is_it).then(Vec::new)
            }
            Self::Whole => (!is_whole(thing, site.timbers).unwrap_or(true)).then(Vec::new),
        }
    }

    /// What a message asks for instead of what is there.
    fn instead(self, is: &[f64], thing: &Value, at: &str, site: &Site<'_>) -> Vec<f64> {
        let mut want = self.numbers();
        match self {
            Self::Place(_) => want.truncate(is.len()),
            Self::OnFloor => want.extend(site.floor_top()),
            Self::Over([x, y]) => {
                // Most sides are where they should be, and show how thick the walls are.
                if let Some((low, high)) = reach(thing, at) {
                    let mut over = [-low.x, -low.y, high.x - x, high.y - y];
                    over.sort_by(f64::total_cmp);
                    let [_, low, high, _] = over;
                    let over = f64::midpoint(low, high).clamp(0.0, THICKEST);
                    want = want.into_iter().map(|want| want + over * 2.0).collect();
                }
            }
            _ => {}
        }
        want
    }

    /// As the lines have it.
    pub fn numbers(self) -> Vec<f64> {
        match self {
            Self::Length(want) | Self::Angle(want) => vec![want],
            Self::Entries(want) | Self::Count(want) => vec![want.into()],
            Self::Point(want) | Self::Over(want) | Self::Middle(want) => want.to_vec(),
            Self::Place(want) => want.to_vec(),
            Self::Way(way) => vec![DVec2::from(way).to_angle().to_degrees()],
            Self::Word(_) | Self::Of(_) | Self::OnFloor | Self::Whole => Vec::new(),
        }
    }
}

/// Whether every timber of a carport on two rows of posts is where its values put it. They say how many posts and rafters
/// there are; the rest shows because one end of a carport is like the other. None if that cannot be said.
fn is_whole(thing: &Value, timbers: &[Timber]) -> Option<bool> {
    if thing.get("stand")?.as_str()? != "free" {
        return None;
    }
    let number = |name: &str| thing.get(name).and_then(Value::as_f64);
    let [length, depth, foot] = [number("length")?, number("depth")?, number("base")?];
    let [clear, pitch] = [number("height")?, number("pitch")?];
    let (start, along) = (point(thing.get("start")?)?, point(thing.get("along")?)?);
    let parts = thing.get("parts")?.as_array()?;
    let own = |timber: &&Timber| parts.iter().any(|id| id.as_u64() == Some(timber.id));
    let [mut posts, mut purlins, mut rafters, mut braces] = [const { Vec::new() }; 4];
    for timber in timbers.iter().filter(own) {
        let kind = match (timber.axis.z.abs(), timber.axis.truncate().dot(along).abs()) {
            (up, _) if up > 0.999_998 => &mut posts,
            (_, along) if along > 0.999_998 => &mut purlins,
            (_, along) if along < 0.001_745 => &mut rafters,
            _ => &mut braces,
        };
        let centre = timber.centre();
        let from = centre.truncate() - start;
        let [low, _] = timber.reach(DVec3::Z);
        kind.push((from.dot(along), from.dot(along.perp()), centre.z, low));
    }
    let near = |is: f64, want: f64| (is - want).abs() < NEAR;
    // In a row all are as high and none is beside it, and it is the same from both ends.
    let is_row = |row: &[(f64, f64, f64, f64)]| {
        let first = row.first();
        row.iter().all(|(u, v, z, _)| {
            first.is_some_and(|first| near(*v, first.1) && near(*z, first.2))
                && row.iter().any(|(other, ..)| near(u + other, length))
        })
    };
    let count = |name, all: &[_]| number(name).is_some_and(|want| near(all.len() as f64, want));
    purlins.sort_by(|a, b| a.1.total_cmp(&b.1));
    let [front, back] = purlins[..] else {
        return Some(false);
    };
    let split = |all: Vec<(f64, f64, f64, f64)>| -> [Vec<_>; 2] {
        let (front, back) = all.into_iter().partition(|own| own.1 < depth / 2.0);
        [front, back]
    };
    let is_right = count("all_posts", &posts) && count("rafters", &rafters) && is_row(&rafters);
    let purlins_lie = near(front.0 * 2.0, length)
        && near(back.0 * 2.0, length)
        && near(front.1 + back.1, depth)
        && near(front.3, foot + clear)
        && near(back.3, front.3 + (back.1 - front.1) * pitch.tan());
    let posts_stand = posts
        .iter()
        .all(|own| near(own.3, foot) && (near(own.1, front.1) || near(own.1, back.1)));
    let [posts, braces] = [split(posts), split(braces)];
    let are_alike =
        |[front, back]: &[Vec<_>; 2]| front.len() == back.len() && is_row(front) && is_row(back);
    Some(is_right && purlins_lie && posts_stand && are_alike(&posts) && are_alike(&braces))
}

impl Measure {
    /// Whether it is no longer what it was before this step.
    fn has_begun(&self, thing: &Value, site: &Site<'_>, found: &Found) -> bool {
        let was = self.was;
        was.is_none_or(|was| was.differs(thing, self.at, site, found).is_some())
    }
}

/// The drawing, and where the step stands in its lesson.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    /// Asked for once a look: the session works them out anew each time.
    pub views: &'a [ConstructionView],
    pub steps: &'static [Step],
    pub index: usize,
    /// What the steps before this one have found, and what was found once.
    pub found: &'a Found,
    pub before: &'a Found,
    /// The step that somebody is at. Past all of them, a value that a later step changes may be anything.
    pub due: usize,
    /// All timbers of the drawing.
    pub timbers: &'a [Timber],
}

/// How far a step is.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct State {
    pub found: Found,
    /// The first thing that is missing, and what differs about it.
    pub missing: Option<usize>,
    pub miss: Option<Miss>,
}

type Thing = (u64, Value);

impl Site<'_> {
    /// The values that are off, with what they are.
    fn off(&self, own: &Built, thing: &Value, found: &Found) -> Vec<(&'static Measure, Vec<f64>)> {
        let off = own.values.iter().filter_map(|value| {
            let is = value.want.differs(thing, value.at, self, found)?;
            (!self.is_for_later(own, value, thing, found)).then_some((value, is))
        });
        off.collect()
    }

    /// Whether it is off only because a later step changes it: it is as that one wants it, or somebody is there already.
    fn is_for_later(&self, own: &Built, value: &Measure, thing: &Value, found: &Found) -> bool {
        if !value.changes {
            return false;
        }
        let steps = self.steps.iter().enumerate().skip(self.index + 1);
        let mut first = None;
        for (index, step) in steps {
            let Goal::Built(all) = step.goal else {
                continue;
            };
            let same = all.iter().filter(|later| later.name == own.name);
            for later in same.flat_map(|later| later.values) {
                let kind = |want: &Want| std::mem::discriminant(want);
                if later.at != value.at || kind(&later.want) != kind(&value.want) {
                    continue;
                }
                first = first.or(Some(index));
                if later.want.differs(thing, later.at, self, found).is_none() {
                    return true;
                }
            }
        }
        first.is_none_or(|first| self.due >= first)
    }

    fn floor_top(&self) -> Option<f64> {
        let floors = self.things(Kind::Floor);
        floors.first()?.1.get("top")?.as_f64()
    }

    fn differs(&self, own: &'static Built, (id, thing): &Thing, found: &Found) -> Option<Miss> {
        let mut off = self.off(own, thing, found);
        // The values come first, the timbers follow them.
        if off.iter().any(|(value, _)| value.want != Want::Whole) {
            off.retain(|(value, _)| value.want != Want::Whole);
        }
        // Whoever changed one of two values wants to hear of that one.
        let mut begun = off.iter();
        let begun = begun.find(|(value, _)| value.has_begun(thing, self, found));
        let (first, is) = begun.or(off.first())?;
        // A gable that was right once is turned back. Any other wall there is none.
        let is_known = |value: &Measure| {
            matches!(value.want, Want::Way(_)) && self.before.get(own.name) == Some(id)
        };
        let mend = if first.want == Want::Whole {
            Mend::Reset(thing.get("construction")?.as_u64()?)
        } else if off
            .iter()
            .all(|(value, _)| value.key.is_some() || is_known(value))
        {
            Mend::Change(own.kind, *id, self.puts(own, thing, found, &off))
        } else {
            Mend::Remove(own.kind, *id)
        };
        let want = first.want.instead(is, thing, first.at, self);
        let miss = Miss::with(first.says, is, &want).mended_by(mend);
        let are_points = matches!(
            first.want,
            Want::Point(_) | Want::Place(_) | Want::Middle(_)
        );
        Some(if are_points { miss.of_points() } else { miss })
    }

    /// What the command that changes the thing has to be told.
    fn puts(
        &self,
        own: &Built,
        thing: &Value,
        found: &Found,
        off: &[(&'static Measure, Vec<f64>)],
    ) -> Vec<(&'static str, Put)> {
        let mut puts: Vec<(&'static str, Put)> = Vec::new();
        for value in own.values {
            let Some(key) = value.key else { continue };
            let is_off = off.iter().any(|(own, _)| std::ptr::eq(*own, value));
            // Both sides of a roof have their pitch from one value.
            if puts.iter().any(|(there, _)| *there == key)
                || !is_off && (key == FROM_WALLS || self.is_for_later(own, value, thing, found))
            {
                continue;
            }
            match value.want {
                _ if key == FROM_WALLS => puts.push((key, Put::Yes)),
                Want::Word(word) => puts.push((key, Put::Word(word))),
                // The ends of the wall say it.
                Want::Way(_) if own.kind == Kind::Wall => {}
                Want::Middle(middle) => {
                    let way = own.values.iter().find_map(|value| match value.want {
                        Want::Way(way) => Some(DVec2::from(way)),
                        _ => None,
                    });
                    if let Some((way, (low, high))) = way.zip(reach(thing, value.at)) {
                        let half = way * (high - low).max_element() / 2.0;
                        let middle = DVec2::from(middle);
                        for (key, at) in [("start", middle - half), ("end", middle + half)] {
                            puts.push((key, Put::Numbers(at.to_array().to_vec())));
                        }
                    }
                }
                Want::OnFloor => {
                    puts.push((key, Put::Numbers(self.floor_top().into_iter().collect())))
                }
                want => puts.push((key, Put::Numbers(want.numbers()))),
            }
        }
        if own.takes_along {
            puts.push(("take_along", Put::Yes));
        }
        puts
    }

    /// Forgets the things that are gone. Whatever is drawn in their place is as new, even with their number.
    pub fn forget(&self, before: &mut Found) {
        for own in Self::built(self.steps) {
            if let Some(id) = before.get(own.name)
                && self.things(own.kind).iter().all(|(there, _)| there != id)
            {
                before.remove(own.name);
            }
        }
    }

    fn things(&self, kind: Kind) -> Vec<Thing> {
        let (name, list) = kind.place();
        let views = self.views.iter().filter(|view| view.kind == name);
        let things = views.flat_map(|view| match list {
            Some(list) => {
                let things = view.params.get(list).and_then(Value::as_array);
                things.cloned().unwrap_or_default()
            }
            None => {
                let mut thing = view.params.clone();
                if let Some(thing) = thing.as_object_mut() {
                    thing.insert("construction".into(), view.id.into());
                    thing.insert("parts".into(), view.elements.clone().into());
                }
                vec![thing]
            }
        });
        let named = things.filter_map(|thing| {
            let id = thing.get("id").or_else(|| thing.get("number"));
            Some((id?.as_u64()?, thing))
        });
        named.collect()
    }

    fn built(steps: &'static [Step]) -> impl Iterator<Item = &'static Built> {
        steps.iter().flat_map(|step| match step.goal {
            Goal::Built(all) => all,
            _ => &[],
        })
    }

    fn earlier(&self) -> impl Iterator<Item = &'static Built> {
        Self::built(self.steps.get(..self.index).unwrap_or_default())
    }

    /// The numbers of this kind that have a name by now, each once.
    fn named(&self, kind: Kind, found: &Found) -> Vec<(&'static str, u64)> {
        let steps = self.steps.get(..=self.index).unwrap_or(self.steps);
        let own = Self::built(steps).filter(|own| own.kind == kind);
        let own = own.filter_map(|own| Some((own.name, *found.get(own.name)?)));
        let mut named: Vec<_> = own.collect();
        named.sort_unstable();
        named.dedup();
        named
    }

    /// Whether a later step asks for this thing.
    fn is_wanted_later(&self, kind: Kind, thing: &Value, found: &Found) -> bool {
        let later = self.steps.get(self.index + 1..).unwrap_or_default();
        let mut later = Self::built(later).filter(|own| own.kind == kind);
        later.any(|own| !found.contains_key(own.name) && self.off(own, thing, found).is_empty())
    }

    /// Which of these things are there, and what differs about the first one that is not.
    pub fn look(&self, goal: &'static [Built]) -> State {
        let mut found = self.found.clone();
        let mut state = State::default();
        for (index, own) in goal.iter().enumerate() {
            let taken = self.named(own.kind, &found);
            let known = found.get(own.name).or_else(|| self.before.get(own.name));
            let things = self.things(own.kind);
            let free = things.iter().filter(|(id, _)| {
                taken
                    .iter()
                    .all(|(name, own_id)| *name == own.name || own_id != id)
            });
            let best = free
                .filter(|(_, thing)| self.off(own, thing, &found).is_empty())
                .min_by_key(|(id, _)| (known != Some(id), *id));
            match best {
                Some((id, _)) => {
                    found.insert(own.name, *id);
                }
                None => {
                    state.missing = state.missing.or(Some(index));
                }
            }
        }
        if let Some(missing) = state.missing.and_then(|index| goal.get(index)) {
            state.miss = self.miss(goal, missing, &found);
        }
        state.found = found;
        state
    }

    fn miss(&self, goal: &'static [Built], missing: &'static Built, found: &Found) -> Option<Miss> {
        let things = self.things(missing.kind);
        let known = found
            .get(missing.name)
            .or_else(|| self.before.get(missing.name));
        if let Some(own) = things.iter().find(|(id, _)| known == Some(id)) {
            let off = self.off(missing, &own.1, found);
            let mut off = off.iter();
            let has_begun = off.any(|(value, _)| value.has_begun(&own.1, self, found));
            return self.differs(missing, own, found).filter(|_| has_begun);
        }
        let newest = self.pending(missing.kind, &things, found)?;
        // Of the things that are missing the one that it is most like.
        let open = goal
            .iter()
            .filter(|own| own.kind == missing.kind && !found.contains_key(own.name));
        let meant = open.min_by_key(|own| self.off(own, &newest.1, found).len());
        self.differs(meant?, newest, found)
    }

    /// The newest thing of a kind that no step has asked for or will.
    fn pending<'t>(&self, kind: Kind, things: &'t [Thing], found: &Found) -> Option<&'t Thing> {
        let named = self.named(kind, found);
        let free = things
            .iter()
            .filter(|(id, _)| named.iter().all(|(_, own)| own != id));
        let free = free.filter(|(_, thing)| !self.is_wanted_later(kind, thing, found));
        free.max_by_key(|(id, _)| *id)
    }

    /// Something that nobody has asked for, of a kind that the lesson has built already.
    pub fn too_many(&self) -> Option<Miss> {
        // What the step has got so far is none of it.
        let found = match self.steps.get(self.index).map(|step| &step.goal) {
            Some(Goal::Built(all)) => self.look(all).found,
            _ => self.found.clone(),
        };
        let mut kinds: Vec<Kind> = Vec::new();
        for own in self.earlier() {
            if !kinds.contains(&own.kind) {
                kinds.push(own.kind);
            }
        }
        kinds.into_iter().find_map(|kind| {
            let things = self.things(kind);
            let (id, _) = self.pending(kind, &things, &found)?;
            let want = self.named(kind, &found).len() as f64;
            let miss = Miss::with(kind.too_many(), &[*id as f64], &[want]);
            Some(miss.mended_by(Mend::Remove(kind, *id)))
        })
    }
}
