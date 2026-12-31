//! Plays typed text into the window and saves a picture of it, for the manual and for checks.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use egui::{
    ColorImage, Context, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton,
    Pos2, RawInput, TouchPhase, pos2, vec2,
};

// Only one picture per process. Never hold this lock while doing the work itself.
static STAGE: Mutex<&str> = Mutex::new("graphics");

pub fn stage(name: &'static str) {
    if let Ok(mut stage) = STAGE.lock() {
        *stage = name;
    }
}

/// A redraw timer cannot interrupt a driver call, nor can a deadline on the readback future.
pub fn watch(start: Instant, options: &crate::options::Options) -> std::io::Result<()> {
    if options.picture.is_none() {
        return Ok(());
    }
    let seconds = options.picture_timeout.unwrap_or(180);
    let limit = Duration::from_secs(u64::from(seconds));
    std::thread::Builder::new()
        .name("picture deadline".into())
        .spawn(move || {
            std::thread::sleep(limit.saturating_sub(start.elapsed()));
            let stage = STAGE.lock().map_or("unknown", |stage| *stage);
            let _ = writeln!(
                std::io::stderr(),
                "fratocad: --picture timed out after {seconds} s: {stage}"
            );
            std::process::exit(4);
        })?;
    Ok(())
}

/// Frames between two steps, so that the window has taken in the last one.
const PAUSE: u32 = 6;
/// Places on the way when something is pulled.
const PULLS: u8 = 4;

#[derive(Debug, PartialEq)]
enum Step {
    Text(String),
    Key(Modifiers, Key),
    Move(Pos2),
    /// Presses or releases a button.
    Button(Pos2, PointerButton, bool),
    /// Turns the wheel by so many points.
    Wheel(f32),
}

/// Reads what is to be typed. `\n` is Enter, `{click 640 400}` a click at that place in the
/// window, `{double 640 400}` two of them and `{right 640 400}` one with the right button.
/// `{drag 640 400 700 400}` pulls from the first place to the second, `{wheel 640 400 120}` turns the wheel
/// there. `{key L}` is the key L with the letter that it writes, `{key Ctrl+Z}` one with others held.
fn steps(typed: &str) -> VecDeque<Step> {
    let mut steps = VecDeque::new();
    for (index, line) in typed.split('\n').enumerate() {
        if index > 0 {
            steps.push_back(Step::Key(Modifiers::NONE, Key::Enter));
        }
        for part in line.split_inclusive('}') {
            let (text, click) = part.split_once('{').unwrap_or((part, ""));
            if !text.is_empty() {
                steps.push_back(Step::Text(text.to_owned()));
            }
            let numbers = |kind: &str| {
                let numbers = click.strip_prefix(kind)?.trim_end_matches('}');
                let numbers = numbers.split_whitespace().map(str::parse::<f32>);
                numbers.collect::<Result<Vec<_>, _>>().ok()
            };
            let place = |kind: &str| match numbers(kind)?.as_slice() {
                [x, y] => Some(pos2(*x, *y)),
                _ => None,
            };
            let clicks = [
                ("click ", PointerButton::Primary, 1),
                ("double ", PointerButton::Primary, 2),
                ("right ", PointerButton::Secondary, 1),
            ];
            let key = click
                .strip_prefix("key ")
                .map(|name| name.trim_end_matches('}'));
            if let Some((modifiers, key)) = key.and_then(held) {
                steps.push_back(Step::Key(modifiers, key));
            }
            if let Some([x, y, points]) = numbers("wheel ").as_deref() {
                steps.push_back(Step::Move(pos2(*x, *y)));
                steps.push_back(Step::Wheel(*points));
            }
            if let Some([x, y, to_x, to_y]) = numbers("drag ").as_deref() {
                let (from, to) = (pos2(*x, *y), pos2(*to_x, *to_y));
                steps.push_back(Step::Move(from));
                steps.push_back(Step::Button(from, PointerButton::Primary, true));
                for pull in 1..=PULLS {
                    let part = f32::from(pull) / f32::from(PULLS);
                    steps.push_back(Step::Move(from + (to - from) * part));
                }
                steps.push_back(Step::Button(to, PointerButton::Primary, false));
            }
            for (kind, button, times) in clicks {
                let Some(place) = place(kind) else {
                    continue;
                };
                steps.push_back(Step::Move(place));
                for _ in 0..times {
                    steps.push_back(Step::Button(place, button, true));
                    steps.push_back(Step::Button(place, button, false));
                }
            }
        }
    }
    steps
}

/// Reads `Ctrl+Shift+Z`.
fn held(keys: &str) -> Option<(Modifiers, Key)> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = keys;
    while let Some((name, more)) = rest.split_once('+') {
        modifiers |= match name {
            "Ctrl" => Modifiers::CTRL | Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            _ => return None,
        };
        rest = more;
    }
    Some((modifiers, Key::from_name(rest)?))
}

pub struct Script {
    steps: VecDeque<Step>,
    picture: Option<PathBuf>,
    /// Whether the window is there for a picture; still true while the picture is taken.
    is_for_picture: bool,
    wait: u32,
}

impl Script {
    pub fn new(typed: &str, picture: Option<PathBuf>) -> Self {
        Self {
            steps: steps(typed),
            is_for_picture: picture.is_some(),
            picture,
            wait: 2 * PAUSE,
        }
    }

    /// Adds the next step to the input of this frame. `ready` is false while solids are built.
    pub fn play(&mut self, ctx: &Context, input: &mut RawInput, ready: bool) {
        // A picture shows its window as if it were in front, whichever is. That holds to the very last frame, the one
        // that is saved.
        if self.is_for_picture {
            (input.events).retain(|event| !matches!(event, Event::WindowFocused(_)));
            input.focused = true;
            let own = input.viewports.entry(input.viewport_id).or_default();
            own.focused = Some(true);
        }
        if self.steps.is_empty() && self.picture.is_none() {
            return;
        }
        ctx.request_repaint();
        // The real mouse stays out of it, so that the same script gives the same picture.
        input.events.retain(|event| {
            !matches!(
                event,
                Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. }
            )
        });
        if !ready || self.wait > 0 {
            self.wait = self.wait.saturating_sub(1);
            return;
        }
        self.wait = PAUSE;
        match self.steps.pop_front() {
            Some(Step::Text(text)) => input.events.push(Event::Text(text)),
            Some(Step::Key(modifiers, key)) => {
                input.events.push(Event::ModifiersChanged(modifiers));
                let event = |pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                };
                input.events.push(event(true));
                if key.name().chars().count() == 1 && modifiers.is_none() {
                    input.events.push(Event::Text(key.name().to_lowercase()));
                }
                input.events.push(event(false));
                input.events.push(Event::ModifiersChanged(Modifiers::NONE));
            }
            Some(Step::Move(place)) => input.events.push(Event::PointerMoved(place)),
            Some(Step::Wheel(points)) => input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, points),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            }),
            Some(Step::Button(place, button, pressed)) => {
                self.wait = 0;
                input.events.push(Event::PointerButton {
                    pos: place,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            None => {
                if let Some(path) = self.picture.take() {
                    take(ctx, path);
                }
            }
        }
    }
}

/// Saves a picture of the window and ends the program. It ends without the question for unsaved
/// changes, because nobody is there to answer; the exit code says whether there is a picture.
fn take(ctx: &Context, path: PathBuf) {
    stage("picture asked for");
    ctx.request_screenshot(move |image| {
        stage("picture read");
        let saved = write(&path, &image);
        if let Err(error) = &saved {
            eprintln!("fratocad: {}: {error}", path.display());
        }
        std::process::exit(i32::from(saved.is_err()));
    });
}

fn write(path: &Path, image: &ColorImage) -> Result<(), png::EncodingError> {
    let size = image
        .resolution()
        .map(|length| u32::try_from(length).unwrap_or(u32::MAX));
    let pixels: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
    stage("file");
    encode(BufWriter::new(File::create(path)?), &pixels, size)
}

/// Writes RGBA pixels as a PNG file.
pub fn encode(
    file: impl Write,
    pixels: &[u8],
    [width, height]: [u32; 2],
) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run just this test in a child, with no window or driver. Even a broken watchdog
    /// leaves no sleeper behind: the parent kills and reaps it after five seconds.
    #[test]
    #[allow(clippy::unwrap_used, clippy::panic)]
    fn a_stalled_picture_ends_at_its_deadline() {
        use std::process::{Command, Stdio};
        const CHILD: &str = "FRATOCAD_STALLED_PICTURE_TEST";
        let start = Instant::now();
        if std::env::var_os(CHILD).is_some() {
            let args = [
                "--profile-folder",
                ".",
                "--picture",
                "out.png",
                "--picture-timeout",
                "1",
            ];
            let options = crate::options::parse(args.map(str::to_owned)).unwrap();
            watch(start, &options).unwrap();
            stage("picture asked for");
            std::thread::sleep(Duration::from_secs(10));
            return;
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "picture::tests::a_stalled_picture_ends_at_its_deadline",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() >= Duration::from_secs(5) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("deadline missed");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(4), "{error}");
        assert!(start.elapsed() >= Duration::from_secs(1));
        assert!(error.contains("picture asked for"), "{error}");
    }

    #[test]
    fn text_keys_and_clicks_are_played_in_order() {
        let at = pos2(640.0, 400.5);
        let none = Modifiers::NONE;
        let expected = [
            Step::Text("balken".into()),
            Step::Key(none, Key::Enter),
            Step::Move(at),
            Step::Button(at, PointerButton::Primary, true),
            Step::Button(at, PointerButton::Primary, false),
            Step::Text("@0;0;500".into()),
            Step::Key(none, Key::Enter),
            Step::Key(none, Key::L),
            Step::Key(Modifiers::CTRL | Modifiers::COMMAND, Key::Z),
            Step::Move(at),
            Step::Wheel(-120.0),
            // A quarter of the way each time.
            Step::Move(pos2(0.0, 0.0)),
            Step::Button(pos2(0.0, 0.0), PointerButton::Primary, true),
            Step::Move(pos2(10.0, 5.0)),
            Step::Move(pos2(20.0, 10.0)),
            Step::Move(pos2(30.0, 15.0)),
            Step::Move(pos2(40.0, 20.0)),
            Step::Button(pos2(40.0, 20.0), PointerButton::Primary, false),
        ];
        assert_eq!(
            steps(
                "balken\n{click 640 400.5}@0;0;500\n{key L}{key Ctrl+Z}{wheel 640 400.5 -120}\
                 {drag 0 0 40 20}"
            ),
            expected
        );
    }
}
