//! Four small roof trusses with real joints, to try the program and for pictures.

use frato_command::{
    CommandError, CommandGroup, CommandHost, CommandSpec, Fallback, Message, ParamKind, ParamSpec,
    Text,
};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// Opens them as a drawing of their own. The window has asked about unsaved changes before.
pub const COMMAND: CommandSpec = CommandSpec {
    id: "help.example",
    word: Text::new("example", "beispiel"),
    label: Text::new("Example: roof truss", "Beispiel: Dachbinder"),
    help: Text::new(
        "Opens the roof truss of the manual as a new drawing, to try things.",
        "Öffnet den Dachbinder aus dem Handbuch als neue Zeichnung, zum Ausprobieren.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: "discard",
        label: Text::new("Discard changes", "Änderungen verwerfen"),
        kind: ParamKind::Flag,
        fallback: Fallback::Flag(false),
    }],
};

/// Starts a new drawing with nothing but the example in it, also if new drawings have a template. It is built
/// aside and taken as a template itself: so there is nothing to save, and no step to take back.
pub fn open(
    session: &mut Session,
    template: Option<std::path::PathBuf>,
) -> Result<(), CommandError> {
    let no_place = |error: std::io::Error| {
        CommandError::Refused(Message::new(
            format!("The example could not be put aside: {}", error.kind()),
            "Das Beispiel ließ sich nicht zwischenspeichern. Ist auf der Festplatte noch Platz?",
        ))
    };
    let folder = tempfile::tempdir().map_err(no_place)?;
    let file = folder.path().join("example.frato");
    let mut aside = Session::with_workers(std::sync::Arc::new(KernelGeometry), 1);
    build(&mut aside)?;
    aside.execute("file.save", &json!({"path": file}))?;
    session.set_template(Some(file));
    let done = session.execute("file.new", &json!({"discard": true}));
    session.set_template(template);
    // A template that cannot be read leaves an empty drawing and a remark.
    match done?.notes.into_iter().next() {
        Some(note) if session.elements().is_empty() => Err(CommandError::Refused(note)),
        _ => Ok(()),
    }
}

/// Starts an empty drawing for a lesson, also if new drawings have a template. The window has asked about unsaved
/// changes before.
pub fn open_empty(
    session: &mut Session,
    template: Option<std::path::PathBuf>,
) -> Result<(), CommandError> {
    session.set_template(None);
    let done = session.execute("file.new", &json!({"discard": true}));
    session.set_template(template);
    done.map(|_| ())
}

/// Span 6000 mm, pitch 30 degrees, one truss every 1250 mm: tie beam, two rafters and king post.
pub fn build(session: &mut Session) -> Result<(), CommandError> {
    let beam = |start: Value, end: Value, width: u32, height: u32, name: &str, group: &str| {
        (
            json!({"start": start, "end": end, "width": width, "height": height, "name": name,
                "material": "C24"}),
            group.to_owned(),
        )
    };
    let beams = [
        beam(
            json!([-3000, -60, 0]),
            json!([3000, -60, 0]),
            120,
            200,
            "Zerrbalken",
            "Binder 1",
        ),
        beam(
            json!([-3374.1016, -40, -65.9877]),
            json!([90, -40, 1934.0123]),
            80,
            180,
            "Sparren",
            "Binder 1",
        ),
        beam(
            json!([3374.1016, 40, -65.9877]),
            json!([-90, 40, 1934.0123]),
            80,
            180,
            "Sparren",
            "Binder 1",
        ),
        beam(
            json!([-50, -50, 200]),
            json!([-50, -50, 1950]),
            100,
            100,
            "Hängepfosten",
            "Binder 1",
        ),
    ];
    for (params, group) in beams {
        let made = session.execute("beam.create", &params)?;
        let group = json!({"elements": [made.value.get("element")], "group": group});
        session.execute("edit.attributes", &group)?;
    }
    for (command, params) in [
        (
            "joint.birdsmouth",
            json!({"rafter": 2, "purlin": 1, "depth": 60}),
        ),
        (
            "joint.birdsmouth",
            json!({"rafter": 3, "purlin": 1, "depth": 60}),
        ),
        ("joint.ridge", json!({"first": 2, "second": 3})),
        ("joint.trim", json!({"guest": 4, "host": 2})),
        ("joint.trim", json!({"guest": 4, "host": 3})),
        (
            "joint.tenon",
            json!({"guest": 4, "host": 1, "width": 60, "length": 60, "play": 1}),
        ),
        (
            "joint.drill",
            json!({"elements": [1, 4], "start": [0, -100, 170], "direction": [0, 1, 0],
                "diameter": 20}),
        ),
        (
            "modify.copy",
            json!({"elements": [1, 2, 3, 4], "by": [0, 1250, 0], "count": 3}),
        ),
        ("list.number", json!({})),
    ] {
        session.execute(command, &params)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four trusses of four timbers. There is nothing to save and nothing to take back, and the next new drawing
    /// has the template of the person again: here none.
    #[test]
    fn the_example_is_a_new_drawing_without_work_in_it() -> Result<(), CommandError> {
        let mut session = Session::new(std::sync::Arc::new(KernelGeometry));
        session.execute(
            "beam.create",
            &json!({"start": [0, 0, 0], "end": [1000, 0, 0]}),
        )?;
        open(&mut session, None)?;
        let document = session.document();
        assert_eq!(session.elements().len(), 16);
        assert!(!document.modified);
        assert_eq!((document.undo, document.redo), (None, None));
        assert_eq!(document.path, None);
        session.execute("file.new", &json!({}))?;
        assert!(session.elements().is_empty());
        Ok(())
    }

    /// The whole chain on the real kernel: commands, joints, solids, scene and part list.
    #[test]
    fn the_truss_is_built_with_real_joints() -> Result<(), CommandError> {
        let geometry = std::sync::Arc::new(frato_session::KernelGeometry);
        let mut session = Session::new(geometry);
        build(&mut session)?;
        session.wait_idle();
        assert!(session.evaluation_notes().is_empty());
        assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
        let mut scene = frato_viewport::Scene::new();
        crate::scene::carry_over(&session.scene(), &mut scene);
        assert_eq!(scene.len(), 16);
        // The two rafters are the same part.
        assert_eq!(session.list("production", None)?.rows.len(), 3);
        // What is deleted leaves the view, too.
        session.execute("edit.delete", &json!({"elements": [4]}))?;
        crate::scene::carry_over(&session.scene(), &mut scene);
        assert_eq!(scene.len(), 15);
        Ok(())
    }
}
