//! The command line: `fratocad [FILE] [--demo] [--picture FILE.png] [--picture-timeout N] [--size 1280x800]
//! [--light | --dark] [--english | --german] [--select 1,2] [--type "text"]
//! [--graphics automatic|dx12|vulkan] [--profile-folder PATH] [--recovery-seconds N] [--classes-key KEY]`, or without a window `fratocad --mcp [FILE] [--folder PATH]...`.
//!
//! Without `--profile-folder` the settings and the copies for recovery are those of the user, but a
//! run that takes a picture touches neither. With it, everything is in that folder.
//! `fratocad --help` shows [`CALLS`].

use std::path::PathBuf;

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use frato_command::{Language, Text};

use crate::file_type::FileType;
use crate::graphics::Interface;
use crate::settings::Profile;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// Opened at the start.
    pub file: Option<PathBuf>,
    /// Shows how the program can be called and ends.
    pub help: bool,
    /// Starts with a small roof truss instead of an empty drawing.
    pub demo: bool,
    /// A DXF plan that lies under the model from the start, at `plan_height` millimetres.
    pub plan: Option<PathBuf>,
    pub plan_height: f64,
    /// Saves a picture of the window once everything is drawn, then ends.
    pub picture: Option<PathBuf>,
    /// Seconds for the whole picture run, including graphics startup.
    pub picture_timeout: Option<u32>,
    /// The size of the window; the one of the last run if it is not given.
    pub size: Option<[f32; 2]>,
    pub light: Option<bool>,
    /// The graphics interface of this run, whatever the settings say.
    pub graphics: Option<Interface>,
    pub english: Option<bool>,
    /// Elements to select at the start.
    pub select: Vec<u64>,
    /// Serves an AI agent on standard input and output instead of opening a window.
    pub mcp: bool,
    /// Folders in which that agent may read and write files.
    pub folders: Vec<PathBuf>,
    /// Typed into the command line at the start; `\n` stands for Enter, `{click 640 400}` for a
    /// click at that place in the window, `{double 640 400}` for a double click, `{right 640 400}` for one with the
    /// right button, `{key L}` for the key L.
    pub typed: String,
    /// Where settings and recovery copies are instead of the user's own places.
    pub profile_folder: Option<PathBuf>,
    /// Seconds between two copies for recovery, for checks; two minutes if not given, ten seconds
    /// for the first one.
    pub recovery_seconds: Option<u64>,
    /// The key below `HKEY_CURRENT_USER` in which the type of `.frato` files is entered instead of the real one, for
    /// checks.
    pub classes: Option<String>,
}

impl Options {
    /// Whether somebody sits before the window. Nobody does when a script types, a picture is taken or an agent
    /// works without a window.
    pub fn has_person(&self) -> bool {
        self.picture.is_none() && self.typed.is_empty() && !self.mcp
    }

    /// Whether this run is somebody's work and no trial with a folder of its own.
    pub fn is_real(&self) -> bool {
        self.has_person() && self.profile_folder.is_none()
    }

    /// Where the files of a drawing without a file go. A trial leaves the documents of the user alone and writes where it
    /// was started.
    pub fn documents(&self) -> Option<PathBuf> {
        self.is_real().then(dirs::document_dir)?
    }

    /// What this run may enter in Windows about `.frato` files: nothing if it is only a trial.
    pub fn file_type(&self) -> Option<FileType> {
        (self.is_real() || self.classes.is_some())
            .then(|| FileType::of_this_program(self.classes.as_deref()))?
    }

    /// Where this run keeps its settings and its copies for recovery. A picture is taken with the
    /// settings it is given and must leave nothing behind, so that it reads and writes the user's
    /// files never; a folder named on the command line is read, and written unless it is a picture.
    pub fn profile(&self) -> Profile {
        match (&self.profile_folder, self.picture.is_some()) {
            (Some(folder), picture) => Profile::in_folder(folder, !picture),
            (None, true) => Profile::none(),
            (None, false) => Profile::user(),
        }
    }
}

/// How the program can be called. The two options that only checks need are left out.
const CALLS: [(&str, Text); 16] = [
    (
        "Dach.frato",
        Text::new("opens this drawing", "öffnet diese Zeichnung"),
    ),
    (
        "--demo",
        Text::new(
            "starts with four small roof trusses",
            "beginnt mit vier kleinen Dachbindern",
        ),
    ),
    (
        "--plan plan.dxf",
        Text::new(
            "lays a DXF plan under the empty model",
            "legt einen DXF-Plan unter das leere Modell",
        ),
    ),
    (
        "--plan-height 3000",
        Text::new(
            "at this height, in millimetres",
            "in dieser Höhe, in Millimetern",
        ),
    ),
    (
        "--german, --english",
        Text::new("language of the window", "Sprache des Fensters"),
    ),
    (
        "--light, --dark",
        Text::new("light or dark colours", "helle oder dunkle Farben"),
    ),
    (
        "--size 1280x800",
        Text::new("size of the window", "Größe des Fensters"),
    ),
    (
        "--graphics vulkan",
        Text::new(
            "draws with this interface this time: automatic, dx12 or vulkan",
            "zeichnet dieses Mal mit dieser Schnittstelle: automatic, dx12 oder vulkan",
        ),
    ),
    (
        "--profile-folder PATH",
        Text::new(
            "settings and copies for recovery in this folder",
            "Einstellungen und Sicherungskopien in diesem Ordner",
        ),
    ),
    (
        "--select 1,2",
        Text::new("selects these timbers", "wählt diese Hölzer aus"),
    ),
    (
        "--type \"text\"",
        Text::new(
            "types this into the command line, \\n is Enter",
            "tippt das in die Befehlszeile, \\n ist Enter",
        ),
    ),
    (
        "--picture picture.png",
        Text::new(
            "saves a picture of the window and ends",
            "speichert ein Bild des Fensters und endet",
        ),
    ),
    (
        "--picture-timeout 180",
        Text::new(
            "seconds for the whole picture run (usually 180)",
            "Sekunden für das ganze Bild einschließlich Programmstart (sonst 180)",
        ),
    ),
    (
        "--mcp",
        Text::new(
            "works for an AI agent, without a window",
            "arbeitet für einen KI-Agenten, ohne Fenster",
        ),
    ),
    (
        "--folder PATH",
        Text::new(
            "a folder in which that agent may read and write",
            "ein Ordner, in dem dieser Agent lesen und schreiben darf",
        ),
    ),
    (
        "--help",
        Text::new("shows these lines", "zeigt diese Zeilen"),
    ),
];

/// The table of calls, in the language that is asked for or else in both.
pub fn help(english: Option<bool>) -> String {
    let table = |language| {
        let title = Text::new(
            "How FratoCAD can be started:",
            "So lässt sich FratoCAD starten:",
        );
        let lines = CALLS.iter().map(|(call, what)| {
            let call = format!("fratocad {call}");
            format!("  {call:<32}{}", what.get(language))
        });
        let lines: Vec<String> = lines.collect();
        format!("{}\n{}\n", title.get(language), lines.join("\n"))
    };
    match english {
        Some(true) => table(Language::English),
        Some(false) => table(Language::German),
        None => format!("{}\n{}", table(Language::German), table(Language::English)),
    }
}

/// The least size of the window, in points.
pub const LEAST_SIZE: [f32; 2] = [720.0, 440.0];

/// The size the window opens with. A smaller one than the least would end the program: the system is told
/// the least size and, for a picture, the largest one, and wants them in this order.
pub fn window_size(wanted: Option<[f32; 2]>) -> [f32; 2] {
    let [width, height] = wanted.unwrap_or([1280.0, 800.0]);
    let [least_width, least_height] = LEAST_SIZE;
    [width.max(least_width), height.max(least_height)]
}

/// The most that a scale of the screen makes of a point. Windows goes up to 500 %.
const LARGEST_SCALE: f32 = 5.0;
/// What every graphics device of the window can draw on a side, in pixels.
const SURE_SIDE: f32 = 8192.0;

/// The size to open the window with. The scale of the screen is known only when it is open, and one that is larger
/// in pixels than the graphics device can draw ends the program. So it opens no larger than what fits at
/// every scale, and gets the size that is wanted, by [`held`], before it is seen.
pub fn first_size(wanted: [f32; 2]) -> [f32; 2] {
    wanted.map(|side| side.min(SURE_SIDE / LARGEST_SCALE))
}

/// The largest side of the window in points, if the device can draw `most` pixels.
pub fn most_side(most: u32, pixels_per_point: f32) -> f32 {
    (most as f32 / pixels_per_point.max(0.1)).floor()
}

/// What Windows adds to a window at the left, right and lower edge without drawing it, in points. A window that
/// somebody put against the edge of the screen goes beyond it by that much.
const UNSEEN_EDGE: f32 = 8.0;

/// Where a window of this outer frame goes, and how large what is in it may be, so that all of it can be seen: `work`
/// is the screen without the taskbar. None if it fits as it is. All in points.
pub fn on_screen(outer: Rect, inner: Vec2, work: Rect) -> Option<(Pos2, Vec2)> {
    let room = Rect::from_min_max(
        work.min - vec2(UNSEEN_EDGE, 0.0),
        work.max + Vec2::splat(UNSEEN_EDGE),
    );
    if room.contains_rect(outer) || !room.is_positive() {
        return None;
    }
    let edges = outer.size() - inner;
    let inner = inner.min(room.size() - edges).max(LEAST_SIZE.into());
    // The title and the upper left corner win where even the least size is too large.
    let place = outer.min.min(room.max - inner - edges).max(room.min);
    Some((place, inner))
}

/// The screen without the taskbar that most of this window is on, both in pixels.
#[cfg(windows)]
pub fn work_area(window: Rect) -> Option<Rect> {
    use winsafe::{HMONITOR, RECT, co};
    let window = RECT {
        left: window.left() as i32,
        top: window.top() as i32,
        right: window.right() as i32,
        bottom: window.bottom() as i32,
    };
    let screen = HMONITOR::MonitorFromRect(window, co::MONITOR::DEFAULTTONEAREST);
    let work = screen.GetMonitorInfo().ok()?.rcWork;
    let [left, top, right, bottom] =
        [work.left, work.top, work.right, work.bottom].map(|side| side as f32);
    Some(Rect::from_min_max(pos2(left, top), pos2(right, bottom)))
}

#[cfg(not(windows))]
pub fn work_area(_: Rect) -> Option<Rect> {
    None
}

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let mut value = || {
            let missing = format!("{argument} needs a value");
            arguments.next().ok_or(missing)
        };
        match argument.as_str() {
            "--help" | "-h" | "/?" => options.help = true,
            "--demo" => options.demo = true,
            "--mcp" => options.mcp = true,
            "--plan" => options.plan = Some(value()?.into()),
            "--plan-height" => {
                let text = value()?;
                options.plan_height = text.parse().map_err(|_| format!("{text} is no height"))?;
            }
            "--folder" => options.folders.push(value()?.into()),
            "--profile-folder" => options.profile_folder = Some(value()?.into()),
            "--classes-key" => {
                let key = value()?;
                let is_own = key.starts_with("Software\\FratoCAD-");
                let wrong = format!("{key} does not begin with Software\\FratoCAD-");
                options.classes = Some(is_own.then_some(key).ok_or(wrong)?);
            }
            "--recovery-seconds" => {
                let text = value()?;
                let seconds = text.parse().ok().filter(|seconds| *seconds <= 3600);
                options.recovery_seconds =
                    Some(seconds.ok_or(format!("{text} is no number of seconds"))?);
            }
            "--graphics" => {
                let text = value()?;
                let named = Interface::named(&text);
                let missing = format!("{text} is none of automatic, dx12 and vulkan");
                options.graphics = Some(named.ok_or(missing)?);
            }
            "--light" => options.light = Some(true),
            "--dark" => options.light = Some(false),
            "--english" => options.english = Some(true),
            "--german" => options.english = Some(false),
            "--picture" => options.picture = Some(value()?.into()),
            "--picture-timeout" => {
                let text = value()?;
                options.picture_timeout =
                    Some(text.parse().ok().filter(|n| *n > 0).ok_or_else(|| {
                        format!("--picture-timeout needs a positive number of seconds, not {text}")
                    })?);
            }
            "--type" => options.typed = value()?.replace("\\n", "\n"),
            "--size" => {
                let text = value()?;
                let wanted = size(&text).ok_or(format!("{text} is no size like 1280x800"))?;
                options.size = Some(wanted);
            }
            "--select" => {
                let text = value()?;
                let ids: Result<Vec<u64>, _> =
                    text.split(',').map(|id| id.trim().parse()).collect();
                options.select = ids.map_err(|_| format!("{text} is no list like 1,2"))?;
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            file if options.file.is_none() => options.file = Some(file.into()),
            other => return Err(format!("only one file can be opened, not also {other}")),
        }
    }
    Ok(options)
}

fn size(text: &str) -> Option<[f32; 2]> {
    let (width, height) = text.split_once('x')?;
    let side = |text: &str| {
        let side: u16 = text.trim().parse().ok()?;
        (200..=8000).contains(&side).then_some(f32::from(side))
    };
    Some([side(width)?, side(height)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &[&str]) -> Result<Options, String> {
        parse(line.iter().map(|word| (*word).to_owned()))
    }

    #[test]
    fn only_a_run_without_a_picture_touches_the_users_own_files() {
        let profile = |line: &[&str]| read(line).unwrap_or_default().profile();
        let folder = std::path::Path::new("x");
        assert_eq!(profile(&["a.frato"]), Profile::user());
        assert_eq!(profile(&["--picture", "p.png"]), Profile::none());
        assert_eq!(
            profile(&["--profile-folder", "x"]),
            Profile::in_folder(folder, true)
        );
        let scripted = ["--picture", "p.png", "--profile-folder", "x"];
        assert_eq!(profile(&scripted), Profile::in_folder(folder, false));

        let documents = |line: &[&str]| read(line).unwrap_or_default().documents();
        assert_eq!(documents(&["a.frato"]), dirs::document_dir());
        for trial in [
            &["--profile-folder", "x"][..],
            &["--type", "liste a.csv"],
            &["--picture", "p.png"],
        ] {
            assert_eq!(documents(trial), None, "{trial:?}");
        }
    }

    #[test]
    fn every_call_that_the_help_names_is_understood() {
        assert!(read(&["--help"]).unwrap_or_default().help);
        for (call, _) in CALLS {
            for call in call.split(", ") {
                let words: Vec<&str> = call.split(' ').collect();
                assert!(read(&words).is_ok(), "{call}");
            }
        }
        let both = help(None);
        assert!(both.contains(&help(Some(true))) && both.contains(&help(Some(false))));
    }

    #[test]
    fn a_window_smaller_than_the_least_gets_the_least_size() {
        for (wanted, expected) in [
            ("700x1000", [720.0, 1000.0]),
            ("1000x300", [1000.0, 440.0]),
            ("200x200", LEAST_SIZE),
            ("1366x768", [1366.0, 768.0]),
            ("7680x4320", [7680.0, 4320.0]),
        ] {
            let size = read(&["--size", wanted]).unwrap_or_default().size;
            assert_eq!(window_size(size), expected, "{wanted}");
            // At the largest scale of Windows, 500 %, no side has more pixels than any device can draw.
            assert!(first_size(expected).iter().all(|side| side * 5.0 <= 8192.0));
        }
        // 8192 pixels are 6553.6 points at 125 %.
        assert_eq!(most_side(8192, 1.25), 6553.0);
    }

    /// A laptop of 1920 x 1080 pixels at 125 % has 1536 x 864 points, 48 of them for the taskbar, so 816 are left. The
    /// title takes 31, the edges that nobody sees 8 on three sides: 1280 x 800 has the frame 1296 x 839.
    #[test]
    fn a_window_opens_where_all_of_it_can_be_seen() {
        let laptop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1536.0, 816.0));
        let second = laptop.translate(vec2(1536.0, -200.0));
        let edges = vec2(16.0, 39.0);
        for (at, inner, work, expected) in [
            // The first start: 816 + 8 - 39 = 785 high, from the upper edge on.
            (
                [100.0, 40.0],
                [1280.0, 800.0],
                laptop,
                Some(([100.0, 0.0], [1280.0, 785.0])),
            ),
            // Kept from a larger screen: 1536 + 16 - 16 wide.
            (
                [-8.0, 0.0],
                [2500.0, 1300.0],
                laptop,
                Some(([-8.0, 0.0], [1536.0, 785.0])),
            ),
            // Small enough, but it hangs out below and on the right: 824 - 639, 1544 - 1016.
            (
                [900.0, 500.0],
                [1000.0, 600.0],
                laptop,
                Some(([528.0, 185.0], [1000.0, 600.0])),
            ),
            // The same on a second screen that begins higher up.
            (
                [1600.0, -100.0],
                [1280.0, 800.0],
                second,
                Some(([1600.0, -200.0], [1280.0, 785.0])),
            ),
            // Put against the left half by Windows, and one with room on all sides: they stay.
            ([-8.0, 0.0], [768.0, 785.0], laptop, None),
            ([100.0, 50.0], [1000.0, 600.0], laptop, None),
            // Not even the least size has room: the title stays in sight.
            (
                [50.0, 50.0],
                [1280.0, 800.0],
                Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 400.0)),
                Some(([-8.0, 0.0], LEAST_SIZE)),
            ),
        ] {
            let inner = Vec2::from(inner);
            let outer = Rect::from_min_size(at.into(), inner + edges);
            let expected = expected.map(|(at, inner)| (Pos2::from(at), Vec2::from(inner)));
            assert_eq!(on_screen(outer, inner, work), expected, "{at:?} {inner:?}");
        }
    }

    #[test]
    fn a_file_and_options_are_told_apart_and_mistakes_are_named() {
        let line = "Dach Süd.frato|--select|1, 2|--size|1920x1080|--graphics|dx12";
        let options = read(&line.split('|').collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(options.graphics, Some(Interface::Direct3D));
        assert_eq!(options.file, Some("Dach Süd.frato".into()));
        assert_eq!(options.select, [1, 2]);
        assert_eq!(options.size, Some([1920.0, 1080.0]));
        for (line, named) in [
            (&["--siez", "1x1"][..], "--siez"),
            (&["--picture"], "--picture"),
            (&["--picture-timeout", "0"], "--picture-timeout"),
            (&["--graphics", "gl"], "gl"),
            (&["--size", "0x99999"], "0x99999"),
            (&["a.frato", "b.frato"], "b.frato"),
        ] {
            let error = read(line).err().unwrap_or_default();
            assert!(error.contains(named), "{line:?}: {error}");
        }
    }
}
