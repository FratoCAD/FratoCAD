//! `sheet.view`: what the window shows, on a sheet. The window says from where one looks and where
//! the parts are cut open; see `docs/specs/commands.md`, "The view on a sheet".

use std::path::PathBuf;

use frato_command::{CommandError, CommandGroup, CommandSpec, Fallback, Outcome, ParamKind};
use frato_drawing::{Dimensions, Direction, PlanPart, PlanView, Section};
use frato_geom::{DVec3, Plane};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    Across, FILE, HIDDEN, Layers, PAPER, PLAN_NAME, Request, SECTION_DEPTH, SHEET_LANGUAGE,
    SectionAsk, direction, section_ask,
};
use crate::commands::refused;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::sheets::{Format, ORIENTATION, Print};
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.view" => session.sheet_of_view(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "sheet.view",
    t("viewsheet", "ansichtsplan"),
    t("Plan of the view", "Plan der Ansicht"),
    t(
        "Draws what the window shows to scale: the same direction and section, the visible parts, as PDF, SVG or DXF.",
        "Zeichnet im Maßstab, was das Fenster zeigt: dieselbe Richtung, derselbe Schnitt, die sichtbaren Hölzer, als PDF, SVG oder DXF.",
    ),
    CommandGroup::List,
    None,
    &[
        FILE,
        p(
            "look",
            "From where: {\"toward\": direction to the viewer or front, back, left, right, top, bottom, \"up\": direction up the sheet}",
            "Von wo: „toward“ die Richtung zum Betrachter oder front, back, left, right, top, bottom, „up“ die Richtung nach oben auf dem Blatt",
            ParamKind::Object,
            Fallback::Optional,
        ),
        p(
            "section",
            "Where the parts are cut open: {\"at\": point, \"toward\": direction to the viewer or front, back, left, right, top, bottom}. With \"across\": {\"right\": direction, \"width\", \"height\"} and a depth only a box is left, `at` in the middle of its front",
            "Wo die Hölzer aufgeschnitten sind: „at“ ein Punkt, „toward“ die Richtung zum Betrachter oder front, back, left, right, top, bottom. Mit „across“: {„right“: Richtung, „width“, „height“} und einer Tiefe bleibt nur ein Quader, „at“ in der Mitte seiner Vorderseite",
            ParamKind::Object,
            Fallback::Optional,
        ),
        SECTION_DEPTH,
        PAPER,
        ORIENTATION,
        HIDDEN,
        PLAN_NAME,
        SHEET_LANGUAGE,
    ],
)];

/// From where one looks at the parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct LookAsk {
    toward: [f64; 3],
    up: [f64; 3],
}

impl LookAsk {
    pub(super) fn of(map: Option<&Map<String, Value>>) -> Result<Self, CommandError> {
        let Some(map) = map else {
            return Ok(Self::level(DVec3::NEG_Y));
        };
        if let Some(key) = map.keys().find(|key| !matches!(&***key, "toward" | "up")) {
            let key: String = key.chars().take(40).collect();
            return Err(bad(
                "look",
                format!("knows only `toward` and `up`, not `{key}`"),
                format!("kennt nur „toward“ und „up“, nicht „{key}“"),
            ));
        }
        let toward = map.get("toward").and_then(direction).ok_or_else(|| {
            bad(
                "look",
                "needs `toward`, a direction or front, back, left, right, top or bottom",
                "braucht „toward“, eine Richtung oder front, back, left, right, top oder bottom",
            )
        })?;
        let Some(up) = map.get("up") else {
            return Ok(Self::level(toward));
        };
        let up = direction(up).map(DVec3::normalize);
        let up = up.filter(|up| up.cross(toward.normalize()).length() > 1e-6);
        let up = up.ok_or_else(|| {
            bad(
                "look",
                "`up` is a direction across `toward`",
                "„up“ ist eine Richtung quer zu „toward“",
            )
        })?;
        Ok(Self {
            toward: toward.to_array(),
            up: up.to_array(),
        })
    }

    /// With the sky up the sheet, or Y if one looks along it.
    fn level(toward: DVec3) -> Self {
        let is_plumb = toward.normalize_or_zero().z.abs() > 1.0 - 1e-9;
        let up = if is_plumb { DVec3::Y } else { DVec3::Z };
        Self {
            toward: toward.to_array(),
            up: up.to_array(),
        }
    }

    /// The direction with its name, if it has one. The camera gives sines, so the last digits do not count.
    fn direction(&self) -> Direction {
        let toward = DVec3::from_array(self.toward).normalize_or_zero();
        let up = DVec3::from_array(self.up);
        let up = (up - toward * up.dot(toward)).normalize_or_zero();
        let named = [
            (Direction::Front, DVec3::NEG_Y, DVec3::Z),
            (Direction::Back, DVec3::Y, DVec3::Z),
            (Direction::Left, DVec3::NEG_X, DVec3::Z),
            (Direction::Right, DVec3::X, DVec3::Z),
            (Direction::Top, DVec3::Z, DVec3::Y),
            (Direction::Bottom, DVec3::NEG_Z, DVec3::NEG_Y),
        ];
        let is_it = |own: &&(Direction, DVec3, DVec3)| {
            own.1.dot(toward) > 1.0 - 1e-9 && own.2.dot(up) > 1.0 - 1e-9
        };
        let named = named.iter().find(is_it).map(|own| own.0);
        named.unwrap_or(Direction::Free { toward, up })
    }

    /// The one view of the sheet. Lengths can only be read off it square to a side of a part.
    pub(super) fn view(
        &self,
        section: Option<&SectionAsk>,
        parts: &[PlanPart],
    ) -> Result<PlanView, CommandError> {
        let mut view = PlanView::new(self.direction()).called("view");
        let toward = DVec3::from_array(self.toward).normalize_or_zero();
        let is_square = parts.iter().any(|part| {
            let sides = [part.frame.x(), part.frame.y(), part.frame.z()];
            sides.iter().any(|way| way.dot(toward).abs() > 1.0 - 1e-9)
        });
        if !is_square {
            view.numbers = false;
            view.dimensions = Dimensions::None;
        }
        if let Some(ask) = section {
            self.cut(ask, &mut view)?;
        }
        Ok(view)
    }

    /// Cuts a view as the window does.
    pub(super) fn cut(&self, ask: &SectionAsk, view: &mut PlanView) -> Result<(), CommandError> {
        let toward = DVec3::from_array(self.toward).normalize_or_zero();
        if let Some(sides) = ask.sides(toward)? {
            // The side that the viewer sees most of is the cut, the others bound what is left. Of equal ones it is the
            // front.
            let open = |plane: &Plane| plane.normal().dot(toward);
            let best = sides.iter().copied().reduce(|best, own| {
                if open(&own) > open(&best) + 1e-6 {
                    own
                } else {
                    best
                }
            });
            view.cut = best.map(|plane| Section { plane, depth: None });
            let others = sides.into_iter().filter(|side| Some(*side) != best);
            view.bounds = others.collect();
            return Ok(());
        }
        let normal = ask.toward.map_or(toward, DVec3::from_array);
        let plane = Plane::new(DVec3::from_array(ask.at), normal);
        let plane = plane.map_err(|_| super::layout::view_error("section"))?;
        if plane.normal().dot(toward) <= LEAST_OPEN {
            return Err(refused(
                "The cut face is seen from its edge or from behind here. Turn the view or the section round.",
                "Die Schnittfläche ist von hier nur von der Kante oder von hinten zu sehen. Drehe die Ansicht oder den Schnitt um.",
            ));
        }
        view.cut = Some(Section {
            plane,
            depth: ask.depth,
        });
        Ok(())
    }

    /// An empty view that is cut as this one, to ask what it leaves.
    pub(super) fn cut_only(&self, ask: &SectionAsk) -> Result<PlanView, CommandError> {
        let mut view = PlanView::new(self.direction());
        self.cut(ask, &mut view)?;
        Ok(view)
    }
}

/// The least size of a box, in mm.
const THINNEST: f64 = 1.0;

impl Across {
    /// Reads the parameter `across` of a section.
    fn of(value: &Value) -> Option<Self> {
        let map = value.as_object()?;
        let is_known = |key: &String| matches!(key.as_str(), "right" | "width" | "height");
        let size = |key: &str| map.get(key)?.as_f64().filter(|size| *size >= THINNEST);
        let own = Self {
            right: direction(map.get("right")?)?.to_array(),
            width: size("width")?,
            height: size("height")?,
        };
        map.keys().all(is_known).then_some(own)
    }
}

impl SectionAsk {
    /// The section of `sheet.view`, which can be a box.
    pub(super) fn of_view(
        map: &Map<String, Value>,
        depth: Option<f64>,
    ) -> Result<Self, CommandError> {
        let mut map = map.clone();
        let across = map.remove("across");
        let mut ask = section_ask(&map, depth)?;
        if let Some(across) = across {
            let across = Across::of(&across).filter(|_| depth.is_some_and(|d| d >= THINNEST));
            ask.across = Some(across.ok_or_else(wrong_box)?);
        }
        Ok(ask)
    }

    pub(super) fn is_box(&self) -> bool {
        self.across.is_some()
    }

    /// The six sides of the box, the front first, their normals outwards. None if it is no box. Without a direction of
    /// its own the front looks to the viewer.
    fn sides(&self, toward: DVec3) -> Result<Option<Vec<Plane>>, CommandError> {
        let (Some(across), Some(depth)) = (&self.across, self.depth) else {
            return Ok(None);
        };
        let normal = self.toward.map_or(toward, DVec3::from_array);
        let normal = normal.try_normalize().ok_or_else(wrong_box)?;
        let right = DVec3::from_array(across.right).normalize_or_zero();
        let right = right - normal * right.dot(normal);
        let right = Some(right).filter(|right| right.length() > 1e-6);
        let right = right.ok_or_else(wrong_box)?.normalize();
        let (up, at) = (normal.cross(right), DVec3::from_array(self.at));
        let (width, height) = (across.width / 2.0, across.height / 2.0);
        let sides = [
            (at, normal),
            (at - normal * depth, -normal),
            (at + right * width, right),
            (at - right * width, -right),
            (at + up * height, up),
            (at - up * height, -up),
        ];
        let sides = sides.map(|(at, normal)| Plane::new(at, normal));
        let sides: Result<Vec<Plane>, _> = sides.into_iter().collect();
        sides.map(Some).map_err(|_| wrong_box())
    }
}

fn wrong_box() -> CommandError {
    bad(
        "section",
        "`across` makes a box: it needs `right`, a direction across `toward`, `width` and `height`, and with them `depth`, each at least 1 mm",
        "„across“ macht einen Quader: Es braucht „right“, eine Richtung quer zu „toward“, „width“ und „height“ und dazu „depth“, jeweils mindestens 1 mm",
    )
}

/// How far a cut face has to turn to the viewer, as the cosine between them: 2 mm of a metre are left of it.
const LEAST_OPEN: f64 = 2e-3;

impl Session {
    fn sheet_of_view(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, german) = self.plan_language(args);
        let print = Print::of(args, language);
        let scope = self.visible_scope()?;
        let section = args.object("section");
        let depth = args.number("depth");
        if section.is_none() && depth.is_some() {
            return Err(bad("depth", "needs a `section`", "braucht einen „section“"));
        }
        let section = section.map(|map| SectionAsk::of_view(map, depth));
        let section = section.transpose()?;
        let name = args.text("name").map(str::trim).filter(|n| !n.is_empty());
        let name = name.unwrap_or(if german { "Ansicht" } else { "View" });
        let key = format!("view {name}");
        let request = Request {
            name: name.to_owned(),
            number: String::new(),
            scope,
            views: Vec::new(),
            look: Some(LookAsk::of(args.object("look"))?),
            section,
            only: None,
            hidden: args.flag("hidden") == Some(true),
            bores: false,
            fasteners: super::Fasteners::default(),
            sheathing: None,
            layers: Layers::All,
            german,
            ground: None,
            permit: None,
            load: None,
            stands: None,
            live: true,
        };
        self.print_plans(vec![(key, request)], &path, format, print)
    }
}
