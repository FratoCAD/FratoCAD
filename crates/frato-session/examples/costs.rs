//! Where the time goes when a drawing is opened, part by part:
//! `cargo run --release -p frato-session --example costs -- FILE [--times 3] [--workers N] [--top 30] [--without 5]`.
//!
//! First the whole drawing as the program opens it, without a window: how long until the parts are known, until all
//! solids are there, and which came last. Then every different part by itself, one after the other: its blank, its cuts, its
//! volume, its mesh and its box, in milliseconds, the least of all runs. The cost of the cuts of a part is shared out evenly over them.
//! With `--without 5` it is also said what the five dearest cost without each of their joints, which takes long.
//!
//! `--corners FILE` writes volume, corners and mesh of every different part in the order of the element numbers, to compare two versions.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use frato_command::CommandHost;
use frato_geom::{Aabb, Cut, Frame};
use frato_kernel::{MeshQuality, Solid as Exact};
use frato_session::{
    Evaluated, Geometry, GeometryError, KernelGeometry, Session, Solid, StepHead, StepItem,
};
use frato_timber::Part;
use serde_json::json;

type Done<T = ()> = Result<T, Box<dyn Error>>;
/// Milliseconds and cuts of one kind of joint, and the numbers of the joints and of the parts.
type OfKind = (f64, usize, BTreeSet<u64>, BTreeSet<u64>);

/// The kernel, and what it was asked to build, when that began and when it ended.
struct Watched {
    begin: Instant,
    seen: Mutex<Vec<(f64, f64, Part)>>,
}

impl Watched {
    fn now(&self) -> f64 {
        self.begin.elapsed().as_secs_f64() * 1000.0
    }
}

struct Handle(Arc<Watched>);

impl Geometry for Handle {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        let begin = self.0.now();
        let done = KernelGeometry.evaluate(part);
        let seen = (begin, self.0.now(), part.clone());
        let mut all = self.0.seen.lock().unwrap_or_else(PoisonError::into_inner);
        all.push(seen);
        done
    }

    fn step(&self, head: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        KernelGeometry.step(head, items)
    }

    fn bounds(&self, solid: &Solid, frame: &Frame) -> Result<Aabb, GeometryError> {
        KernelGeometry.bounds(solid, frame)
    }
}

/// What the parts are called and what joins them.
#[derive(Default)]
struct Names {
    parts: HashMap<u64, String>,
    groups: HashMap<u64, String>,
    joints: HashMap<u64, String>,
}

fn open(file: &str, workers: usize, names: &mut Names) -> Done<Vec<(f64, f64, Part)>> {
    let watched = Arc::new(Watched {
        begin: Instant::now(),
        seen: Mutex::default(),
    });
    let geometry = Arc::new(Handle(Arc::clone(&watched)));
    let mut session = match workers {
        0 => Session::new(geometry),
        _ => Session::with_workers(geometry, workers),
    };
    let path = std::path::absolute(file)?;
    let opened = session.execute("file.open", &json!({ "path": path }));
    opened.map_err(|error| error.to_string())?;
    let command = watched.now();
    session.wait_idle();
    let done = watched.now();
    for element in session.elements() {
        let text = format!("{} {}", element.group, element.name);
        names.groups.insert(element.id, element.group.clone());
        names.parts.insert(element.id, text.trim().to_owned());
    }
    for joint in session.joints() {
        names.joints.insert(joint.id, joint.edit_command.to_owned());
    }
    let mut seen = watched.seen.lock().unwrap_or_else(PoisonError::into_inner);
    let mut seen = std::mem::take(&mut *seen);
    seen.sort_by(|a, b| a.1.total_cmp(&b.1));
    let first = seen.iter().map(|own| own.0).fold(f64::INFINITY, f64::min);
    let sum: f64 = seen.iter().map(|own| own.1 - own.0).sum();
    println!(
        "{} parts, {} joints, {} different solids | read {command:.0}, first solid begun {first:.0}, all done {done:.0} ms, solids together {sum:.0} ms",
        names.parts.len(),
        names.joints.len(),
        seen.len()
    );
    let late = seen.iter().rev().take(6);
    let late = late.map(|(from, to, part)| format!("{} {from:.0}-{to:.0}", part.element));
    println!("  last: {}", late.collect::<Vec<_>>().join(", "));
    Ok(seen)
}

/// Blank, cuts, volume, mesh and box, in ms; the first and the last answer are kept to be written.
fn steps(part: &Part) -> Option<([f64; 5], Exact)> {
    let cuts: Vec<Cut> = part.cuts.iter().map(|own| own.cut.clone()).collect();
    let mut last = Instant::now();
    let mut lap = || {
        let ms = last.elapsed().as_secs_f64() * 1000.0;
        last = Instant::now();
        ms
    };
    let blank = Exact::from_shape(&part.blank).ok()?;
    let first = lap();
    let solid = blank.cut(&cuts).ok()?;
    let second = lap();
    solid.volume().ok()?;
    let third = lap();
    solid.mesh(MeshQuality::Display).ok()?;
    let fourth = lap();
    solid.bounds().ok()?;
    Some(([first, second, third, fourth, lap()], solid))
}

struct Cost {
    part: Part,
    times: [f64; 5],
    faces: usize,
}

impl Cost {
    fn sum(&self) -> f64 {
        self.times.iter().sum()
    }
}

fn cut_time(part: &Part, leaves: Option<u64>) -> f64 {
    let cuts = part.cuts.iter().filter(|own| Some(own.joint.0) != leaves);
    let cuts: Vec<Cut> = cuts.map(|own| own.cut.clone()).collect();
    let run = || {
        let begin = Instant::now();
        let _ = Exact::build(&part.blank, &cuts);
        begin.elapsed().as_secs_f64() * 1000.0
    };
    run().min(run())
}

fn main() -> Done {
    let mut words = std::env::args().skip(1);
    let file = words.next().ok_or("name a drawing")?;
    let (mut times, mut workers, mut top, mut corners) = (3_usize, 0_usize, 30_usize, None);
    let mut without = 0_usize;
    while let Some(word) = words.next() {
        let value = words.next().ok_or(format!("{word} needs a value"))?;
        match word.as_str() {
            "--times" => times = value.parse()?,
            "--workers" => workers = value.parse()?,
            "--top" => top = value.parse()?,
            "--without" => without = value.parse()?,
            "--corners" => corners = Some(value),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let mut names = Names::default();
    let mut seen = Vec::new();
    for _ in 0..times.max(1) {
        seen = open(&file, workers, &mut names)?;
    }
    seen.sort_by_key(|own| own.2.element);
    if let Some(path) = corners {
        std::fs::write(path, looks(&seen)?)?;
    }
    if top == 0 {
        return Ok(());
    }

    let mut costs = Vec::new();
    for (.., part) in seen {
        let mut best: Option<Cost> = None;
        for _ in 0..2 {
            let Some((times, solid)) = steps(&part) else {
                break;
            };
            let new = Cost {
                part: part.clone(),
                times,
                faces: solid.counts()?.faces,
            };
            if best.as_ref().is_none_or(|old| new.sum() < old.sum()) {
                best = Some(new);
            }
        }
        costs.extend(best);
    }
    costs.sort_by(|a, b| b.sum().total_cmp(&a.sum()));
    let whole: f64 = costs.iter().map(Cost::sum).sum();
    println!(
        "one after the other, on one thread: {whole:.0} ms in {} solids",
        costs.len()
    );
    for (index, name) in ["blank", "cuts", "volume", "mesh", "box"]
        .iter()
        .enumerate()
    {
        let of = costs.iter().filter_map(|own| own.times.get(index));
        println!("  {name:<8}{:>9.0} ms", of.sum::<f64>());
    }

    let mut kinds: BTreeMap<&str, OfKind> = BTreeMap::new();
    for own in &costs {
        let [_, cutting, ..] = own.times;
        let each = cutting / own.part.cuts.len().max(1) as f64;
        for cut in &own.part.cuts {
            let kind = names.joints.get(&cut.joint.0).map_or("?", String::as_str);
            let entry = kinds.entry(kind).or_default();
            entry.0 += each;
            entry.1 += 1;
            entry.2.insert(cut.joint.0);
            entry.3.insert(own.part.element.0);
        }
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    println!("\ncuts by kind of joint: ms, cuts, joints, solids");
    for (kind, (ms, cuts, joints, parts)) in kinds {
        let (joints, parts) = (joints.len(), parts.len());
        println!("  {kind:<28}{ms:>8.0}{cuts:>6}{joints:>6}{parts:>6}");
    }

    let mut groups: BTreeMap<String, (f64, usize)> = BTreeMap::new();
    for own in &costs {
        let id = own.part.element.0;
        let blank = format!("{:?}", own.part.blank);
        let blank = blank.split([' ', '(', '{']).next().unwrap_or_default();
        let cuts = match own.part.cuts.len() {
            0 => "no cut",
            1 => "1 cut",
            2..=5 => "2 to 5 cuts",
            _ => "more cuts",
        };
        let group = names.groups.get(&id).cloned().unwrap_or_default();
        for name in [format!("blank {blank}, {cuts}"), format!("group {group}")] {
            let entry = groups.entry(name).or_default();
            entry.0 += own.sum();
            entry.1 += 1;
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    println!("\nall steps by blank and by group: ms, solids");
    for (name, (ms, solids)) in groups {
        println!("  {name:<44}{ms:>8.0}{solids:>6}");
    }

    let mut held = 0.0;
    println!(
        "\nthe dearest: ms (blank, cuts, volume, mesh, box), faces, part; joints: how many cuts, ms saved without it"
    );
    for (index, own) in costs.iter().take(top).enumerate() {
        held += own.sum();
        let [a, b, c, d, e] = own.times;
        let id = own.part.element.0;
        let name = names.parts.get(&id).map_or("", String::as_str);
        println!(
            "{:>7.0} ({a:.0}, {b:.0}, {c:.0}, {d:.0}, {e:.0}) {:>4} faces  #{id} {name}, {:.0} mm",
            own.sum(),
            own.faces,
            own.part.gross_length()
        );
        let mut joints: BTreeMap<u64, usize> = BTreeMap::new();
        for cut in &own.part.cuts {
            *joints.entry(cut.joint.0).or_default() += 1;
        }
        let whole = if index < without {
            cut_time(&own.part, None)
        } else {
            0.0
        };
        let mut line = String::from("        ");
        for (joint, cuts) in joints {
            let kind = names.joints.get(&joint).map_or("?", String::as_str);
            write!(line, " #{joint} {kind} x{cuts}")?;
            if index < without {
                let saved = whole - cut_time(&own.part, Some(joint));
                write!(line, " {saved:.0}")?;
            }
            line.push(';');
        }
        println!("{line}");
    }
    println!("these together {held:.0} of {whole:.0} ms");
    Ok(())
}

/// Volume, corners and mesh of every part, with every digit.
fn looks(seen: &[(f64, f64, Part)]) -> Done<String> {
    let next = AtomicUsize::new(0);
    let made = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some((.., part)) = seen.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let look = look(part);
                    let mut made = made.lock().unwrap_or_else(PoisonError::into_inner);
                    made.insert(part.element, look);
                }
            });
        }
    });
    let made = made.into_inner().unwrap_or_else(PoisonError::into_inner);
    let lines: Result<Vec<_>, _> = made.into_values().collect();
    Ok(lines?.concat())
}

fn look(part: &Part) -> Result<String, std::fmt::Error> {
    let mut text = String::new();
    {
        match KernelGeometry.evaluate(part) {
            Ok(done) => {
                let corners = KernelGeometry.corners(&done.solid).map_err(|e| e.message);
                let around = KernelGeometry.bounds(&done.solid, &Frame::WORLD);
                let mesh = &done.mesh;
                writeln!(
                    text,
                    "{} {:?} {corners:?} {around:?} {:?} {:?} {:?}",
                    part.element, done.volume, mesh.positions, mesh.triangles, mesh.edges
                )?;
            }
            Err(error) => writeln!(text, "{} {error}", part.element)?,
        }
    }
    Ok(text)
}
