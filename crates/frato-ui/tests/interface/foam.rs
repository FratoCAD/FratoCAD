//! Nobody finds out about the can of foam from the window, and the drawing never knows of it.

use egui::Key;
use frato_command::CommandHost;
use serde_json::json;

use crate::host::{self, Host};
use crate::stage::Stage;

#[test]
fn a_saying_brings_the_foam_and_nothing_else_hears_of_it() {
    let folder = host::folder();
    let mut stage = Stage::new(Host::truss());
    let state = |stage: &mut Stage, name: &str| {
        let path = folder.join(name);
        let before = stage.host().document();
        let (undo, state) = (before.undo.map(|undo| undo.de), before.state);
        stage.host().run("file.save", &json!({"path": path}));
        (std::fs::read(path).unwrap(), before.modified, undo, state)
    };
    stage.write("balken 0;0;0 5000;0;0 80 240\n");
    // Saved once, so that it is not changed any more.
    state(&mut stage, "0.frato");
    let before = state(&mut stage, "1.frato");
    let commands = stage.commands().len();
    for no in [
        "passt, wackelt und hat Lust",
        "passt wackelt",
        "Passt, wackelt und hat Luft nicht",
    ] {
        stage.write(no).write("\n");
        assert!(!stage.window().foams(), "{no}");
        stage.press(Key::Escape).press(Key::Escape);
        assert_eq!(stage.line(), "");
    }
    for saying in [
        "Passt, wackelt und hat Luft",
        "passt wackelt und hat luft",
        "  PASST,WACKELT   und hat Luft. ",
    ] {
        stage.write(saying);
        assert!(!stage.window().foams());
        // The line itself is the only place where it can be read, and no command is offered for it.
        assert!(!stage.shows("Schaum"), "{saying}");
        stage.write("\n");
        assert!(stage.window().foams(), "{saying}");
        assert_eq!(stage.line(), "");
        assert_eq!(stage.commands().len(), commands, "{saying}");
        assert_eq!(state(&mut stage, "2.frato"), before, "{saying}");
        stage.window().end_foam();
        assert_eq!(state(&mut stage, "3.frato"), before, "{saying}");
        stage.press(Key::ArrowUp);
        assert!(!stage.line().to_lowercase().contains("passt"));
        stage.press(Key::Escape).press(Key::Escape);
    }
    // A command ends it, whether it asks something or not, and so does what opens over the window: a dialog, or the
    // question about the changes that the timber here makes.
    stage.write("balken 0;0;0 5000;0;0 80 240\n");
    for command in ["balken\n", "wählen mode=all\n", "einstellungen\n", "neu\n"] {
        stage.write("passt wackelt und hat luft\n");
        assert!(stage.window().foams());
        stage.write(command);
        assert!(!stage.window().foams(), "{command}");
        stage.window().end_foam();
        stage.press(Key::Escape).press(Key::Escape);
    }
}
