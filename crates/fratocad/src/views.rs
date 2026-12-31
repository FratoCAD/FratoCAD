//! The commands of the 3D view. The window shows them beside the session's commands; they change
//! what is seen, never the model.

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text,
};
use frato_geom::DVec3;
use frato_viewport::{
    DisplayMode, Projection, Scene, Section, StandardView, ViewportState, WorkPlane,
};
use serde_json::Value;

pub const fn view(
    id: &'static str,
    word: Text,
    label: Text,
    help: Text,
    shortcut: Option<&'static str>,
) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::Edit,
        shortcut,
        params: &[],
    }
}

const fn asks(name: &'static str, label: Text, kind: ParamKind) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind,
        fallback: Fallback::Optional,
    }
}

/// Turning and zooming by a line, for whoever works without a mouse or wants the same view again.
pub const TURN: CommandSpec = CommandSpec {
    id: "view.turn",
    word: Text::new("viewpoint", "blick"),
    label: Text::new("Look from an angle", "Blick nach Winkeln"),
    help: Text::new(
        "Turns the view to an angle and zooms it. `viewpoint 30 20` looks from the front, 30 degrees to the \
         right and 20 degrees from above; `viewpoint zoom=2` shows everything twice as large.",
        "Dreht die Ansicht auf einen Winkel und vergrößert sie. `blick 30 20` blickt von vorne, 30 Grad nach \
         rechts gedreht und 20 Grad von oben; `blick zoom=2` zeigt alles doppelt so groß.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        asks(
            "from",
            Text::new(
                "Direction (0 front, 90 right)",
                "Richtung (0 vorne, 90 rechts)",
            ),
            ParamKind::Angle,
        ),
        asks(
            "up",
            Text::new(
                "Height (0 level, 90 from above)",
                "Höhe (0 waagerecht, 90 von oben)",
            ),
            ParamKind::Angle,
        ),
        asks(
            "zoom",
            Text::new("Size (2 twice as large)", "Größe (2 doppelt so groß)"),
            ParamKind::Number,
        ),
        asks(
            "at",
            Text::new("Middle (point)", "Mitte (Punkt)"),
            ParamKind::Point,
        ),
    ],
};

const fn needs(name: &'static str, label: Text) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind: ParamKind::Point,
        fallback: Fallback::Required,
    }
}

const fn stands(key: &'static str, label: Text) -> Choice {
    Choice {
        key,
        label,
        also: &[],
    }
}

const PLUMB: &str = "plumb";
const LEVEL: &str = "level";
const STANDS: [Choice; 3] = [
    stands("points", Text::new("as the points lie", "wie die Punkte")),
    stands(PLUMB, Text::new("plumb", "lotrecht")),
    stands(LEVEL, Text::new("level", "waagerecht")),
];

/// The work plane through three points. It asks for them like every command that needs points.
pub const PLANE_POINTS: CommandSpec = CommandSpec {
    id: "view.plane_points",
    word: Text::new("pointplane", "punktebene"),
    label: Text::new(
        "Work plane through three points",
        "Arbeitsebene durch drei Punkte",
    ),
    help: Text::new(
        "Every point that is clicked lies in the plane through these three. `plumb` stands it upright and \
         `level` lays it level, both through the first point; that evens out points that were measured.",
        "Jeder angeklickte Punkt liegt in der Ebene durch diese drei. `lotrecht` stellt sie senkrecht, \
         `waagerecht` legt sie flach, beides durch den ersten Punkt; das gleicht gemessene Punkte aus.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        needs("first", Text::new("First point", "Erster Punkt")),
        needs("second", Text::new("Second point", "Zweiter Punkt")),
        needs("third", Text::new("Third point", "Dritter Punkt")),
        ParamSpec {
            name: "stand",
            label: Text::new("Evened out", "Ausgerichtet"),
            kind: ParamKind::Choice(&STANDS),
            fallback: Fallback::Text("points"),
        },
    ],
};

/// The plane that [`PLANE_POINTS`] is told.
pub fn plane_of(params: &Value) -> Result<WorkPlane, Message> {
    /// Points nearer to the line through the other two say nothing about the plane, in millimetres.
    const NEAR: f64 = 0.1;
    let on_a_line = || {
        Message::new(
            "The three points lie on one line. They must form a triangle.",
            "Die drei Punkte liegen auf einer Linie. Sie müssen ein Dreieck bilden.",
        )
    };
    let [a, b, c] = ["first", "second", "third"].map(|name| point(params, name));
    let missing = || Message::new("Three points are needed.", "Es braucht drei Punkte.");
    let (a, b, c) = (
        a.ok_or_else(missing)?,
        b.ok_or_else(missing)?,
        c.ok_or_else(missing)?,
    );
    let plane = WorkPlane::from_three_points(a, b, c).ok_or_else(on_a_line)?;
    // Along the plane's Y, so square to the line from the first point to the second.
    if a.distance(b) < NEAR || plane.to_local(c).y.abs() < NEAR {
        return Err(on_a_line());
    }
    match params.get("stand").and_then(Value::as_str) {
        Some(PLUMB) => plane.plumb().ok_or_else(|| {
            Message::new(
                "The three points lie level, so nothing says which way an upright plane should face.",
                "Die drei Punkte liegen waagerecht. Daraus geht nicht hervor, wohin eine senkrechte Ebene \
                 zeigen soll.",
            )
        }),
        Some(LEVEL) => plane.level().ok_or_else(on_a_line),
        _ => Ok(plane),
    }
}

fn point(params: &Value, name: &str) -> Option<DVec3> {
    let [x, y, z] = serde_json::from_value::<[f64; 3]>(params.get(name)?.clone()).ok()?;
    Some(DVec3::new(x, y, z))
}

/// Carries out [`TURN`].
pub fn turn(params: &Value, viewport: &mut ViewportState) -> Result<(), Message> {
    let number = |name: &str| params.get(name).and_then(Value::as_f64);
    let zoom = number("zoom");
    if zoom.is_some_and(|zoom| !(0.001..=1000.0).contains(&zoom)) {
        return Err(Message::new(
            "The size must lie between 0.001 and 1000: 2 shows everything twice as large, 0.5 half as large.",
            "Die Größe muss zwischen 0,001 und 1000 liegen: 2 zeigt alles doppelt so groß, 0,5 halb so groß.",
        ));
    }
    viewport.look_from(number("from"), number("up"), zoom, point(params, "at"));
    Ok(())
}

pub const COMMANDS: [CommandSpec; 29] = [
    view(
        "view.top",
        Text::new("top", "oben"),
        Text::new("From above", "Von oben"),
        Text::new(
            "Looks down on the model.",
            "Blickt von oben auf das Modell.",
        ),
        Some("Alt+1"),
    ),
    view(
        "view.front",
        Text::new("front", "vorne"),
        Text::new("From the front", "Von vorne"),
        Text::new("Looks along the Y axis.", "Blickt entlang der Y-Achse."),
        Some("Alt+2"),
    ),
    view(
        "view.right",
        Text::new("right", "rechts"),
        Text::new("From the right", "Von rechts"),
        Text::new("Looks against the X axis.", "Blickt gegen die X-Achse."),
        Some("Alt+3"),
    ),
    view(
        "view.back",
        Text::new("back", "hinten"),
        Text::new("From behind", "Von hinten"),
        Text::new("Looks against the Y axis.", "Blickt gegen die Y-Achse."),
        Some("Alt+4"),
    ),
    view(
        "view.left",
        Text::new("left", "links"),
        Text::new("From the left", "Von links"),
        Text::new("Looks along the X axis.", "Blickt entlang der X-Achse."),
        Some("Alt+5"),
    ),
    view(
        "view.bottom",
        Text::new("below", "unten"),
        Text::new("From below", "Von unten"),
        Text::new("Looks up at the model.", "Blickt von unten auf das Modell."),
        Some("Alt+6"),
    ),
    view(
        "view.space",
        Text::new("space", "schräg"),
        Text::new("In space", "Schräg von oben"),
        Text::new(
            "Shows three sides of the model at once.",
            "Zeigt drei Seiten des Modells auf einmal.",
        ),
        Some("Alt+0"),
    ),
    view(
        "view.fit",
        Text::new("whole", "alles"),
        Text::new("The whole model", "Ganzes Modell"),
        Text::new(
            "Moves and zooms until the whole model can be seen.",
            "Schiebt und zoomt, bis das ganze Modell zu sehen ist.",
        ),
        Some("Alt+F"),
    ),
    view(
        "view.projection",
        Text::new("parallel", "parallel"),
        Text::new("Perspective or parallel", "Perspektive oder parallel"),
        Text::new(
            "Changes between perspective and parallel projection.",
            "Wechselt zwischen perspektivischer und paralleler Darstellung.",
        ),
        Some("Alt+P"),
    ),
    view(
        "view.display",
        Text::new("showas", "anzeigeart"),
        Text::new("Next way to show the model", "Nächste Darstellung"),
        Text::new(
            "Goes round: wireframe, wireframe without hidden lines, bodies in colour, bodies with \
             material.",
            "Geht reihum: Drahtmodell, Drahtmodell ohne verdeckte Linien, Körper in Farbe, Körper \
             mit Material.",
        ),
        Some("Alt+D"),
    ),
    view(
        "view.wireframe",
        Text::new("wireframe", "drahtmodell"),
        Text::new("Wireframe", "Drahtmodell"),
        Text::new(
            "Shows all edges in the colour of the part, also those at the back.",
            "Zeigt alle Kanten in der Farbe des Bauteils, auch die hinteren.",
        ),
        None,
    ),
    view(
        "view.hidden_lines",
        Text::new("visiblelines", "sichtkanten"),
        Text::new(
            "Wireframe without hidden lines",
            "Drahtmodell ohne verdeckte Linien",
        ),
        Text::new(
            "Shows only the edges that nothing hides. `picture hidden=yes` dashes the others.",
            "Zeigt nur die Kanten, die nichts verdeckt. Mit `bild hidden=ja` sind die \
             anderen gestrichelt zu sehen.",
        ),
        None,
    ),
    view(
        "view.colour",
        Text::new("coloured", "farbig"),
        Text::new("Bodies in colour", "Körper in Farbe"),
        Text::new(
            "Shows solid bodies in the colour of the part, of its name or of its material.",
            "Zeigt geschlossene Körper in der Farbe des Bauteils, seines Namens oder seines \
             Materials.",
        ),
        None,
    ),
    view(
        "view.material",
        Text::new("textured", "textur"),
        Text::new("Bodies with material", "Körper mit Material"),
        Text::new(
            "Shows solid bodies with the grain or the structure of their material.",
            "Zeigt geschlossene Körper mit Maserung oder Struktur ihres Materials.",
        ),
        None,
    ),
    view(
        "view.plane_face",
        Text::new("plane", "ebene"),
        Text::new("Work on this face", "Auf dieser Fläche arbeiten"),
        Text::new(
            "Every point that is clicked lies in the plane of the face that was clicked last.",
            "Jeder angeklickte Punkt liegt in der Ebene der Fläche, die zuletzt angeklickt wurde.",
        ),
        Some("Alt+E"),
    ),
    view(
        "view.plane_view",
        Text::new("sheet", "bildebene"),
        Text::new("Work in the picture plane", "In der Bildebene arbeiten"),
        Text::new(
            "Every point that is clicked lies in a plane that faces you.",
            "Jeder angeklickte Punkt liegt in einer Ebene, auf die du gerade blickst.",
        ),
        Some("Alt+B"),
    ),
    view(
        "view.plane_off",
        Text::new("free", "frei"),
        Text::new("Without a work plane", "Ohne Arbeitsebene"),
        Text::new(
            "Points lie on the parts again, and beside them on the main plane you look at.",
            "Punkte liegen wieder auf den Hölzern und daneben in der Hauptebene, auf die du blickst.",
        ),
        Some("Alt+G"),
    ),
    view(
        "view.section",
        Text::new("section", "schnittebene"),
        Text::new("Section view", "Schnittansicht"),
        Text::new(
            "Takes away what lies before a plane: the work plane, or else an upright or level one \
             through the point clicked last. The arrow in the view moves it.",
            "Nimmt weg, was vor einer Ebene liegt: vor der Arbeitsebene, sonst vor einer lot- oder \
             waagerechten durch den zuletzt angeklickten Punkt. Der Pfeil in der Ansicht verschiebt \
             sie.",
        ),
        Some("Alt+S"),
    ),
    view(
        "view.section_in",
        Text::new("inwards", "einwärts"),
        Text::new("Section deeper", "Schnittansicht tiefer"),
        Text::new(
            "Moves the section by 50 mm away from you.",
            "Schiebt die Schnittansicht um 50 mm von dir weg.",
        ),
        Some("Alt+PageDown"),
    ),
    view(
        "view.section_out",
        Text::new("outwards", "auswärts"),
        Text::new("Section nearer", "Schnittansicht näher"),
        Text::new(
            "Moves the section by 50 mm towards you.",
            "Schiebt die Schnittansicht um 50 mm auf dich zu.",
        ),
        Some("Alt+PageUp"),
    ),
    view(
        "view.section_turn",
        Text::new("otherside", "gegenseite"),
        Text::new("Section from the other side", "Schnittansicht umdrehen"),
        Text::new(
            "Shows what the section has taken away, and takes away the rest.",
            "Zeigt, was die Schnittansicht weggenommen hat, und nimmt den Rest weg.",
        ),
        None,
    ),
    view(
        "view.section_off",
        Text::new("uncut", "ungeschnitten"),
        Text::new("Without section", "Ohne Schnittansicht"),
        Text::new(
            "Shows the whole model again.",
            "Zeigt wieder das ganze Modell.",
        ),
        Some("Alt+Shift+S"),
    ),
    view(
        "view.face",
        Text::new("lookat", "ansehen"),
        Text::new("Look at this face", "Auf diese Fläche blicken"),
        Text::new(
            "Looks square onto the face that was clicked last.",
            "Blickt gerade auf die Fläche, die zuletzt angeklickt wurde.",
        ),
        Some("Alt+A"),
    ),
    view(
        "view.zoom",
        Text::new("magnify", "lupe"),
        Text::new("Zoom to a box", "Ausschnitt vergrößern"),
        Text::new(
            "Draw a box with the left button; it then fills the view.",
            "Mit der linken Taste einen Rahmen ziehen; er füllt danach die Ansicht.",
        ),
        Some("Alt+Z"),
    ),
    view(
        "view.along_length",
        Text::new("lengthways", "längsachse"),
        Text::new("Along the part", "Entlang der Länge"),
        Text::new(
            "Looks along the length of the part that was clicked last, at its end.",
            "Blickt entlang der Länge des Bauteils, das zuletzt angeklickt wurde, auf sein Ende.",
        ),
        None,
    ),
    view(
        "view.along_width",
        Text::new("widthways", "breitenachse"),
        Text::new("Across the part", "Entlang der Breite"),
        Text::new(
            "Looks along the width of the part that was clicked last, at its side.",
            "Blickt entlang der Breite des Bauteils, das zuletzt angeklickt wurde, auf seine Seite.",
        ),
        None,
    ),
    view(
        "view.along_height",
        Text::new("heightways", "höhenachse"),
        Text::new("Down onto the part", "Entlang der Höhe"),
        Text::new(
            "Looks along the height of the part that was clicked last, at its upper side.",
            "Blickt entlang der Höhe des Bauteils, das zuletzt angeklickt wurde, auf seine Oberseite.",
        ),
        None,
    ),
    view(
        "view.paper",
        Text::new("drawing", "strichbild"),
        Text::new("As a drawing", "Als Zeichnung"),
        Text::new(
            "Dark lines on white paper, for pictures. The same command again goes back.",
            "Dunkle Linien auf weißem Papier, für Bilder. Derselbe Befehl noch einmal geht zurück.",
        ),
        Some("Alt+Shift+D"),
    ),
    view(
        "view.fasteners",
        Text::new("smallparts", "kleinteile"),
        Text::new("Show or hide bolts", "Verbindungsmittel ein und aus"),
        Text::new(
            "Shows or hides bolts, screws, dowels and plates.",
            "Blendet Bolzen, Schrauben, Dübel und Bleche ein oder aus.",
        ),
        None,
    ),
];

/// The ways to show the model with the last part of their command, which is also their name in the settings
/// and in a saved view.
pub const MODES: [(DisplayMode, &str); 4] = [
    (DisplayMode::Wireframe, "wireframe"),
    (DisplayMode::HiddenLine, "hidden_lines"),
    (DisplayMode::Colour, "colour"),
    (DisplayMode::Material, "material"),
];

pub fn mode_named(name: &str) -> Option<DisplayMode> {
    let mut modes = MODES.iter();
    modes.find(|(_, own)| *own == name).map(|(mode, _)| *mode)
}

/// The name of a mode; none for the one on paper.
pub fn name_of(mode: DisplayMode) -> Option<&'static str> {
    let mut modes = MODES.iter();
    modes.find(|(own, _)| *own == mode).map(|(_, name)| *name)
}

/// The command of [`COMMANDS`] with this id.
pub fn spec(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.id == id)
}

/// The command that goes to a mode.
pub fn spec_of(mode: DisplayMode) -> Option<&'static CommandSpec> {
    match name_of(mode) {
        Some(name) => {
            let is_meant = |spec: &&CommandSpec| spec.id.strip_prefix("view.") == Some(name);
            COMMANDS.iter().find(is_meant)
        }
        None => spec("view.paper"),
    }
}

/// Whether the command changes the way the model is shown.
pub fn shows_mode(id: &str) -> bool {
    let mut commands = DisplayMode::WORK.into_iter().chain([DisplayMode::Paper]);
    id == "view.display" || commands.any(|mode| spec_of(mode).is_some_and(|spec| spec.id == id))
}

/// The commands whose effect is seen now, for their buttons. `plane` is the one that set the work plane.
pub fn switched_on(
    viewport: &ViewportState,
    scene: &Scene,
    plane: &'static str,
) -> Vec<&'static str> {
    let mode = spec_of(viewport.display).map(|spec| spec.id);
    let is_parallel = viewport.camera.projection == Projection::Parallel;
    let others = [
        (is_parallel, "view.projection"),
        (viewport.input.plane.is_some(), plane),
        (scene.section().is_some(), "view.section"),
    ];
    let others = others.into_iter().filter(|(on, _)| *on).map(|(_, id)| id);
    mode.into_iter().chain(others).collect()
}

/// What the keys move the section by, in millimetres.
const STEP: f64 = 50.0;

/// Square to the main axis one looks along, so that the cut can be measured. From an ordinary
/// position in space a cut upright through the building tells more than a level one.
pub fn new_section(viewport: &ViewportState, scene: &Scene) -> Option<Section> {
    let section = if let Some(plane) = &viewport.input.plane {
        Section::from_plane(plane)
    } else {
        let sides = [(DVec3::X, 1.0), (DVec3::Y, 1.0), (DVec3::Z, 0.6)];
        let to_viewer = -viewport.camera.forward();
        let share = |(axis, weight): &(DVec3, f64)| axis.dot(to_viewer).abs() * weight;
        let sides = sides.into_iter();
        let (normal, _) = sides.max_by(|a, b| share(a).total_cmp(&share(b)))?;
        let point = viewport.active_point();
        Section::new(point.or_else(|| Some(scene.bounds()?.centre()))?, normal)
    }?;
    Some(facing(section, viewport))
}

/// So that the side towards the viewer is taken away.
pub fn facing(section: Section, viewport: &ViewportState) -> Section {
    if section.normal().dot(viewport.camera.forward()) > 0.0 {
        section.turned()
    } else {
        section
    }
}

pub fn nothing_to_cut() -> Message {
    Message::new(
        "There is nothing to cut open yet.",
        "Es gibt noch nichts aufzuschneiden.",
    )
}

fn section(id: &str, viewport: &ViewportState, scene: &mut Scene) -> Result<(), Message> {
    let present = || {
        scene.section().copied().ok_or_else(|| {
            Message::new(
                "There is no section view yet. The word section makes one.",
                "Noch keine Schnittansicht. Das Wort schnittebene macht eine.",
            )
        })
    };
    let next = match id {
        "view.section" if scene.is_empty() => return Err(nothing_to_cut()),
        "view.section" => new_section(viewport, scene),
        "view.section_in" => Some(present()?.moved(-STEP)),
        "view.section_out" => Some(present()?.moved(STEP)),
        "view.section_turn" => Some(present()?.turned()),
        _ => None,
    };
    scene.set_section(next);
    Ok(())
}

/// Carries out one of [`COMMANDS`]; the error says what is missing.
pub fn run(id: &str, viewport: &mut ViewportState, scene: &mut Scene) -> Result<(), Message> {
    if let Some(mode) = id.strip_prefix("view.").and_then(mode_named) {
        viewport.display = mode;
        return Ok(());
    }
    let view = match id {
        "view.top" => StandardView::Top,
        "view.front" => StandardView::Front,
        "view.right" => StandardView::Right,
        "view.back" => StandardView::Back,
        "view.left" => StandardView::Left,
        "view.bottom" => StandardView::Bottom,
        "view.space" => StandardView::Isometric,
        "view.fit" => {
            viewport.request_fit();
            return Ok(());
        }
        "view.projection" => {
            viewport.toggle_projection();
            return Ok(());
        }
        "view.display" => {
            viewport.display = viewport.display.next();
            return Ok(());
        }
        "view.plane_face" | "view.face" => {
            let missing = || {
                Message::new(
                    "Click a flat face first.",
                    "Zuerst eine ebene Fläche anklicken.",
                )
            };
            let face = viewport.active().map(|pick| (pick.item, pick.face));
            let (item, face) = face.ok_or_else(missing)?;
            if id == "view.plane_face" {
                let plane = WorkPlane::from_face(scene, item, face);
                viewport.set_work_plane(Some(plane.ok_or_else(missing)?));
            } else if !viewport.view_face(scene, item, face) {
                return Err(missing());
            }
            return Ok(());
        }
        "view.along_length" | "view.along_width" | "view.along_height" => {
            let axis = match id {
                "view.along_length" => 0,
                "view.along_width" => 1,
                _ => 2,
            };
            let item = viewport.active().map(|pick| pick.item);
            if item.is_some_and(|item| viewport.view_along(scene, item, axis)) {
                return Ok(());
            }
            return Err(Message::new(
                "Click a part first.",
                "Zuerst ein Bauteil anklicken.",
            ));
        }
        "view.zoom" => {
            viewport.start_zoom_box();
            return Ok(());
        }
        "view.paper" => {
            viewport.toggle_paper();
            return Ok(());
        }
        "view.fasteners" => {
            scene.show_parts(!scene.parts_shown());
            return Ok(());
        }
        _ if id.starts_with("view.section") => return section(id, viewport, scene),
        "view.plane_view" => {
            let plane = WorkPlane::from_view(&viewport.camera);
            viewport.set_work_plane(Some(plane));
            return Ok(());
        }
        "view.plane_off" => {
            viewport.set_work_plane(None);
            return Ok(());
        }
        _ => {
            return Err(Message::new(
                format!("unknown: {id}"),
                format!("unbekannt: {id}"),
            ));
        }
    };
    viewport.set_view(view);
    Ok(())
}

/// Shows another drawing: a plan alone from above, because it is flat. What comes after it is seen in
/// space again; otherwise one goes on looking the same way.
pub fn arrive(viewport: &mut ViewportState, is_plan: bool, was_plan: &mut bool) {
    match (is_plan, std::mem::replace(was_plan, is_plan)) {
        (true, _) => viewport.set_view(StandardView::Top),
        (false, true) => viewport.set_view(StandardView::Isometric),
        (false, false) => viewport.request_fit(),
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc};

    use frato_command::Language;
    use frato_geom::{Frame, Mesh};
    use frato_ui::input::{FURTHER, command, find};
    use frato_viewport::SceneItem;
    use serde_json::json;

    use super::*;

    /// The command line reads one word, so two commands with the same word, or a word in two
    /// parts, could not be typed. The further words must not belong to another command either.
    #[test]
    fn every_command_has_words_of_its_own() {
        let own = [
            TURN,
            PLANE_POINTS,
            crate::section_at::AXIS,
            crate::section_at::SLAB,
            crate::looks::BEFORE,
            crate::looks::AFTER,
            crate::looks::NEAR,
            crate::preferences::SIDES,
            crate::preferences::ALONG,
            crate::preferences::JOISTS,
            crate::measure::COMMAND,
            crate::agents::COMMAND,
            crate::look::COMMAND,
            crate::axes::COLOURS,
            crate::axes::OF_PART,
            crate::snaps::MOUSE,
            crate::graphics::COMMAND,
            crate::manual::COMMAND,
            crate::truss::COMMAND,
            crate::preferences::ABOUT,
            crate::file_type::COMMAND,
            crate::cutaway::COMMAND,
        ];
        let all = frato_session::SPECS.iter().chain(&COMMANDS).chain(&own);
        let all = all.chain(&crate::snaps::COMMANDS);
        let all = all.chain(&crate::walk::COMMANDS);
        let all = all
            .chain(&crate::preferences::COMMANDS)
            .chain(&crate::usual::COMMANDS)
            .chain(&crate::updates::COMMANDS)
            .chain(&frato_ui::WINDOW_COMMANDS);
        for language in [Language::German, Language::English] {
            let mut words = HashMap::new();
            for spec in all.clone() {
                let word = spec.word.get(language);
                assert!(!word.contains(char::is_whitespace), "{word}");
                let other = words.insert(word, spec.id);
                assert_eq!(other, None, "{word} is also {}", spec.id);
            }
        }
        let all: Vec<_> = all.copied().collect();
        for (word, meaning) in FURTHER {
            // Behind the command stands the value that the word says as well.
            let id = meaning.split_whitespace().next();
            for language in [Language::German, Language::English] {
                let found = find(&all, word, language).map(|spec| spec.id);
                assert_eq!(found, id, "{word}");
                let typed = command(&all, word, language).map(|(spec, end)| (spec.id, end));
                assert_eq!(typed, id.map(|id| (id, word.len())), "{word} as a line");
            }
        }
    }

    #[test]
    fn every_command_that_is_offered_is_carried_out() {
        for spec in COMMANDS {
            let mut viewport = ViewportState::default();
            let done = run(spec.id, &mut viewport, &mut Scene::new());
            // Without a click there is no face, and in an empty drawing nothing to cut; everything
            // else works.
            let needs = match spec.id {
                "view.plane_face" | "view.face" => Some("Fläche"),
                id if id.starts_with("view.along") => Some("Bauteil"),
                "view.section_off" => None,
                id if id.starts_with("view.section") => Some("schn"),
                _ => None,
            };
            let missing = done.err().map(|reason| reason.de.to_lowercase());
            let says = |part: &str| missing.as_ref().is_some_and(|text| text.contains(part));
            let as_said = needs.map_or(missing.is_none(), |part| says(&part.to_lowercase()));
            assert!(as_said, "{}: {missing:?}", spec.id);
        }
    }

    /// What the three points say, and what they cannot say.
    #[test]
    fn three_points_make_a_plane_or_a_reason_why_not() {
        // Along X, and the third one 600 back and 800 up: a slope. It faces (1,0,0) × (0,0.6,0.8).
        let slope = [
            [0.0, 0.0, 500.0],
            [1000.0, 0.0, 500.0],
            [300.0, 600.0, 1300.0],
        ];
        let level = [[0.0, 0.0, 500.0], [1000.0, 0.0, 500.0], [0.0, 900.0, 503.0]];
        let line = [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [4000.0, 0.05, 0.0]];
        let twice = [[7.0, 0.0, 0.0], [7.0, 0.0, 0.0], [0.0, 900.0, 0.0]];
        let cases = [
            (slope, None, Ok([0.0, -0.8, 0.6])),
            (slope, Some("plumb"), Ok([0.0, -1.0, 0.0])),
            (slope, Some("level"), Ok([0.0, 0.0, 1.0])),
            (level, Some("plumb"), Err("waagerecht")),
            (line, None, Err("Linie")),
            (twice, Some("level"), Err("Linie")),
        ];
        for ([first, second, third], stand, expected) in cases {
            let mut told = json!({"first": first, "second": second, "third": third});
            if let Some(stand) = stand {
                told["stand"] = json!(stand);
            }
            match (plane_of(&told), expected) {
                (Ok(plane), Ok(normal)) => {
                    assert!(
                        plane.normal.distance(DVec3::from_array(normal)) < 1e-9,
                        "{told}"
                    );
                    assert_eq!(plane.origin, DVec3::from_array(first), "{told}");
                }
                (Err(reason), Err(part)) => assert!(reason.de.contains(part), "{told}"),
                (found, _) => panic!("{told}: {found:?}"),
            }
        }
    }

    /// One key goes round all four, and paper leads back to where one came from. The button of what is seen
    /// is marked.
    #[test]
    fn the_ways_to_show_the_model_follow_each_other() {
        let mut viewport = ViewportState::default();
        let mut scene = Scene::new();
        let mut step = |id: &str| {
            run(id, &mut viewport, &mut scene).unwrap();
            switched_on(&viewport, &scene, "")
        };
        for (id, shown) in [
            ("view.display", "view.wireframe"),
            ("view.display", "view.hidden_lines"),
            ("view.paper", "view.paper"),
            ("view.paper", "view.hidden_lines"),
            ("view.display", "view.colour"),
            ("view.display", "view.material"),
            ("view.display", "view.wireframe"),
            ("view.colour", "view.colour"),
            ("view.paper", "view.paper"),
            ("view.display", "view.wireframe"),
        ] {
            assert_eq!(step(id), [shown], "{id}");
        }
    }

    /// The angles count as one says them: 0 from the front, 90 from the right, the height above the horizon.
    #[test]
    fn a_line_turns_the_view_and_zooms_it() {
        let mut viewport = ViewportState::default();
        let mut go = |params: Value| {
            let done = turn(&params, &mut viewport);
            let camera = viewport.camera;
            let eye = (camera.eye() - camera.target) / camera.distance;
            (done.is_ok(), eye, camera.distance)
        };
        let (_, _, usual) = go(serde_json::json!({}));
        let degrees = |value: f64| value.to_radians();
        // cos 30 = 0.866, sin 30 = 0.5
        for (from, up, eye) in [
            (0.0, 0.0, DVec3::NEG_Y),
            (90.0, 0.0, DVec3::X),
            (450.0, 0.0, DVec3::X),
            (30.0, 0.0, DVec3::new(0.5, -0.866, 0.0)),
            (0.0, 30.0, DVec3::new(0.0, -0.866, 0.5)),
            (0.0, 200.0, DVec3::Z),
        ] {
            let params = serde_json::json!({"from": degrees(from), "up": degrees(up)});
            let (_, seen, far) = go(params);
            assert!((seen - eye).length() < 1e-3, "{from} {up}: {seen}");
            assert_eq!(far, usual);
        }
        let zoomed = |zoom: f64| serde_json::json!({ "zoom": zoom });
        assert!((go(zoomed(2.0)).2 - usual / 2.0).abs() < 1e-9);
        for wrong in [0.0, -1.0, 1e9] {
            let (done, _, far) = go(zoomed(wrong));
            assert!(!done && (far - usual / 2.0).abs() < 1e-9, "{wrong}");
        }
    }

    /// On a drawing a side is parallel. The corner view is as it was, unless somebody has chosen since.
    #[test]
    fn views_from_a_side_are_parallel_and_the_corner_view_is_as_before() {
        use Projection::{Parallel, Perspective};
        let seen = |sides_parallel: bool, ids: &[&str]| -> Vec<Projection> {
            let mut viewport = ViewportState::default();
            viewport.sides_parallel = sides_parallel;
            let mut scene = Scene::new();
            let step = |id: &&str| {
                run(id, &mut viewport, &mut scene).unwrap();
                viewport.camera.projection
            };
            ids.iter().map(step).collect()
        };
        let there_and_back = ["view.front", "view.right", "view.space"];
        assert_eq!(
            seen(true, &there_and_back),
            [Parallel, Parallel, Perspective]
        );
        assert_eq!(seen(false, &there_and_back), [Perspective; 3]);
        let chosen = ["view.projection", "view.top", "view.space"];
        assert_eq!(seen(true, &chosen), [Parallel; 3]);
        let changed = ["view.top", "view.projection", "view.space"];
        assert_eq!(seen(true, &changed), [Parallel, Perspective, Perspective]);
    }

    /// A beam of 2 m along X, 80 wide and 200 high, seen from the front and from above.
    #[test]
    fn a_plan_is_seen_from_above_and_a_model_after_it_in_space() {
        let mut viewport = ViewportState::default();
        let mut was_plan = false;
        let mut from = |viewport: &mut ViewportState, is_plan| {
            arrive(viewport, is_plan, &mut was_plan);
            let camera = viewport.camera;
            (camera.yaw, camera.forward().z < -0.999)
        };
        // Whoever has turned the view keeps it from one model to the next.
        viewport.camera.yaw = 1.25;
        assert_eq!(from(&mut viewport, false), (1.25, false));
        assert!(from(&mut viewport, true).1);
        assert!(from(&mut viewport, true).1);
        let usual = ViewportState::default().camera.yaw;
        assert_eq!(from(&mut viewport, false), (usual, false));
    }

    #[test]
    fn the_section_faces_the_viewer_and_moves_away_from_him() {
        let mut scene = Scene::new();
        let mesh = Mesh {
            positions: vec![
                DVec3::ZERO,
                DVec3::new(2000.0, 80.0, 0.0),
                DVec3::new(0.0, 80.0, 200.0),
            ],
            normals: vec![DVec3::Z; 3],
            triangles: vec![[0, 1, 2]],
            ..Mesh::default()
        };
        scene.insert(SceneItem::new(1, Arc::new(mesh), Frame::WORLD, [0.5; 3]));
        let mut viewport = ViewportState::default();
        // (view, a point that stays after one step inwards, one that is taken away)
        let cases = [
            // The middle is at y 40. One looks along +Y, so y 0..90 is gone after 50 mm.
            (
                "view.front",
                DVec3::new(0.0, 91.0, 0.0),
                DVec3::new(0.0, 89.0, 0.0),
            ),
            // The middle is at z 100. One looks down, so everything above z 50 is gone.
            (
                "view.top",
                DVec3::new(0.0, 0.0, 49.0),
                DVec3::new(0.0, 0.0, 51.0),
            ),
        ];
        for (view, stays, goes) in cases {
            for id in [view, "view.section", "view.section_in"] {
                run(id, &mut viewport, &mut scene).unwrap();
            }
            let keeps = |scene: &Scene, point| scene.section().unwrap().keeps(point);
            assert!(keeps(&scene, stays) && !keeps(&scene, goes), "{view}");
            run("view.section_turn", &mut viewport, &mut scene).unwrap();
            assert!(
                !keeps(&scene, stays) && keeps(&scene, goes),
                "{view} turned"
            );
        }
        // A work plane comes first, whatever one looks at.
        let slope = DVec3::new(0.0, -1.0, 1.0).normalize();
        let plane = WorkPlane::new(DVec3::ZERO, DVec3::X, slope);
        viewport.set_work_plane(plane);
        run("view.section", &mut viewport, &mut scene).unwrap();
        assert!((scene.section().unwrap().normal() - slope).length() < 1e-9);
        run("view.section_off", &mut viewport, &mut scene).unwrap();
        assert_eq!(scene.section(), None);
    }
}
