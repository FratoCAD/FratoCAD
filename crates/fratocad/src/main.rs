//! FratoCAD for Windows: joins the session, the window and the 3D view.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod angles;
mod app;
mod arrivals;
mod axes;
mod can;
mod clipboard;
mod crash;
mod cutaway;
mod export_permissions;
mod file_type;
mod graphics;
mod hanging;
mod installer;
mod kept;
mod look;
mod looks;
mod manual;
mod measure;
mod options;
mod picture;
mod preferences;
mod quiet;
mod recovery;
mod releases;
mod restart;
mod scene;
mod section;
mod section_at;
mod settings;
mod signs;
mod snaps;
#[cfg(windows)]
mod splash;
mod studio;
mod trial;
mod truss;
mod turn_axis;
mod updates;
mod usual;
mod views;
mod walk;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;

use frato_command::{CommandError, CommandHost};
use serde_json::json;

fn main() -> ExitCode {
    let started = std::time::Instant::now();
    // Libraries come from the program and from Windows, never from the folder it was started in.
    #[cfg(windows)]
    if let Err(error) = winsafe::SetDllDirectory(Some("")) {
        eprintln!("fratocad: the search for libraries could not be narrowed: {error}");
    }
    let options = match options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("fratocad: {message}; fratocad --help shows all calls");
            return ExitCode::from(2);
        }
    };
    if options.help {
        show(&options::help(options.english));
        return ExitCode::SUCCESS;
    }
    if options.mcp {
        return match serve(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("fratocad: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if let Err(error) = picture::watch(started, &options) {
        eprintln!("fratocad: --picture: {error}");
        return ExitCode::FAILURE;
    }
    #[cfg(windows)]
    let splash = options.has_person().then(splash::start);
    let profile = options.profile();
    let handoff = restart::Handoff::begin(&options, profile.recovery_folder());
    let mut stored = settings::load(&profile);
    if options.has_person() && profile.is_new() {
        stored.window.language = settings::first_language(sys_locale::get_locale().as_deref());
    }
    let interactive = options.has_person();
    let taking_picture = options.picture.is_some();
    let language = stored.window.language;
    if let Some(folder) = profile.note_folder().filter(|_| profile.may_write()) {
        crash::watch(folder.to_path_buf());
    }
    let variable = std::env::var("WGPU_BACKEND").ok();
    let chosen = graphics::decide(
        options.graphics,
        variable.as_deref(),
        stored.graphics,
        graphics::is_there,
    );
    let size = options::window_size(options.size.or(stored.frame.size));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(concat!("FratoCAD ", env!("CARGO_PKG_VERSION")))
        .with_inner_size(options::first_size(size))
        .with_min_inner_size(options::LEAST_SIZE)
        .with_icon(egui::IconData {
            rgba: include_bytes!("../assets/window-icon.rgba").to_vec(),
            width: 64,
            height: 64,
        });
    if options.size.is_none() {
        if let Some(place) = stored.frame.position {
            viewport = viewport.with_position(place);
        }
        viewport = viewport.with_maximized(stored.frame.maximized);
    }
    if options.picture.is_some() {
        // A picture gets the size it is asked for, also on a smaller screen. Its window opens without taking the
        // keyboard: whoever is typing in another one goes on.
        viewport = viewport
            .with_active(false)
            .with_clamp_size_to_monitor_size(false)
            .with_max_inner_size(options::first_size(size));
    }
    let window = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: graphics::configuration(chosen.interface),
        ..Default::default()
    };
    // Lend the window its drawing. Keep it alive across the entire renderer teardown.
    let mut drawing = None;
    let owner = &mut drawing;
    let run = move || {
        picture::stage("window");
        eframe::run_native(
            "FratoCAD",
            window,
            Box::new(move |context| {
                picture::stage("script");
                let mut app = app::App::new(context, options, profile, stored, handoff);
                #[cfg(windows)]
                drop(splash);
                app.wants_size(size, !taking_picture);
                app.say(chosen.remark);
                Ok(Box::new(owner.insert(Box::new(app)).as_mut()))
            }),
        )
    };
    // Nothing goes on after it; whoever sat before the window hears why it is gone.
    let result = catch_unwind(AssertUnwindSafe(run));
    if let Some(app) = &mut drawing {
        app.check_device();
    }
    let said = match result {
        Ok(Ok(())) => {
            if let Some(mut app) = drawing {
                app.finish();
                // Only now, so that the installer finds this window closed. Until it has started, its file stays held.
                let started = app
                    .installer()
                    .map_or(Ok(()), |installer| installer.start());
                if let Err(message) = started {
                    show(message.get(language));
                }
            }
            return ExitCode::SUCCESS;
        }
        Ok(Err(error)) => {
            eprintln!("fratocad: {error}");
            graphics::no_window(&error)
        }
        Err(_) => crash::farewell(),
    };
    if let Some(mut app) = drawing {
        app.rescue();
    }
    if interactive {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("FratoCAD")
            .set_description(said.get(language))
            .show();
    }
    ExitCode::FAILURE
}

/// Prints the text, or shows it in a box: a program with a window has no output of its own in the command prompt
/// of Windows.
fn show(text: &str) {
    #[cfg(windows)]
    if std::os::windows::io::AsRawHandle::as_raw_handle(&std::io::stdout()).is_null() {
        rfd::MessageDialog::new()
            .set_title("FratoCAD")
            .set_description(text)
            .show();
        return;
    }
    println!("{text}");
}

/// Works for one AI agent without a window.
fn serve(options: &options::Options) -> Result<(), String> {
    let mut session = without_window(options).map_err(|error| error.to_string())?;
    agents::serve_stdio(&mut session, &options.folders)
}

fn without_window(options: &options::Options) -> Result<frato_session::Session, CommandError> {
    let mut session = agents::session(&options.profile());
    // Resolve first-use materials with the same reach as later MCP commands.
    session.reach_of_catalog(Some(frato_session::CatalogReach {
        folders: options.folders.clone(),
        may_choose: true,
    }));
    if options.demo {
        truss::build(&mut session)?;
    }
    if let Some(file) = &options.file {
        let path = frato_io_native::paths::start_file(file).map_err(|error| {
            let why = frato_io_native::reason(&error);
            CommandError::Refused(frato_command::Message::new(
                format!("Cannot open {}: {}", file.display(), why.en),
                format!("{} lässt sich nicht öffnen: {}", file.display(), why.de),
            ))
        })?;
        session.execute("file.open", &json!({ "path": path }))?;
    }
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_save_checks_the_resolved_start_file() -> Result<(), Box<dyn std::error::Error>> {
        let cwd = std::env::current_dir()?;
        let folder = tempfile::tempdir_in(&cwd)?;
        let root = folder.path();
        let file = root.join("Long drawing name.frato");
        let options = options::Options {
            profile_folder: Some(root.to_owned()),
            mcp: true,
            ..options::Options::default()
        };
        without_window(&options)?.execute("file.save", &json!({"path": file}))?;
        std::fs::create_dir(root.join("sub"))?;
        let mut names = vec![
            file.strip_prefix(&cwd)?.to_owned(),
            root.join("sub/../Long drawing name.frato"),
        ];
        if cfg!(windows) {
            // The volume may have short names switched off. Ask only for this fixture.
            let output = std::process::Command::new("cmd")
                .current_dir(root)
                .args([
                    "/D",
                    "/C",
                    "for",
                    "%I",
                    "in",
                    "(Long*.frato)",
                    "do",
                    "@echo",
                    "%~snxI",
                ])
                .output()?;
            assert!(output.status.success());
            let short = std::str::from_utf8(&output.stdout)?.trim();
            if short.contains('~') {
                names.push(root.join(short));
            }
        }
        let policy = frato_io_native::paths::PathPolicy::none().allow_write(root);
        for (i, name) in names.into_iter().enumerate() {
            let mut agent = without_window(&options::Options {
                file: Some(name),
                profile_folder: Some(root.to_owned()),
                mcp: true,
                ..options::Options::default()
            })?;
            let y = i * 500;
            agent.execute("beam.create", &json!({"start":[0,y,0], "end":[1000,y,0]}))?;
            assert!(
                frato_io_native::paths::PathPolicy::none()
                    .during(|| agent.execute("file.save", &json!({})))
                    .is_err()
            );
            policy.during(|| agent.execute("file.save", &json!({})))?;
            assert!(!agent.document().modified);
            assert_eq!(
                agent.document().path,
                Some(frato_io_native::paths::start_file(&file)?)
            );
        }
        Ok(())
    }

    /// What an agent draws carries the firm of the user, but it can neither change nor ask for it.
    #[test]
    fn an_agent_without_a_window_draws_for_the_firm_and_leaves_it_as_it_is() -> Result<(), String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let sheets = json!({"firm": "Zimmerei Holzwurm", "address": ["Sägeweg 7"]});
        let stored = json!({ "sheets": sheets }).to_string();
        std::fs::write(folder.path().join("settings.json"), stored)
            .map_err(|error| error.to_string())?;
        let options = options::Options {
            demo: true,
            profile_folder: Some(folder.path().to_owned()),
            ..options::Options::default()
        };
        let mut session = without_window(&options).map_err(|error| error.to_string())?;
        for (id, params) in [
            ("sheet.firm", json!({"name": "Other"})),
            ("sheet.title", json!({"name": "Own"})),
            ("sheet.setup", json!({"punch": "left"})),
        ] {
            assert!(session.execute(id, &params).is_err(), "{id}");
        }
        let asked = session.execute("sheet.titles", &json!({}));
        let asked = asked.map_err(|error| error.to_string())?.value.to_string();
        assert!(!asked.contains("Holzwurm") && !asked.contains("Sägeweg"));
        let sheet = folder.path().join("a.svg");
        let plan = session.execute("sheet.plan", &json!({ "path": sheet }));
        plan.map_err(|error| error.to_string())?;
        let sheet = std::fs::read_to_string(sheet).map_err(|error| error.to_string())?;
        assert!(sheet.contains("Zimmerei Holzwurm"));
        Ok(())
    }
}
