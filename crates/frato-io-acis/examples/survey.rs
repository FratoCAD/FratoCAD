//! Reads ACIS streams and prints what becomes of their bodies.
//!
//! `cargo run --release -p frato-io-acis --example survey [file...]`, without a file every `.sab` file
//! below `FRATOCAD_SAMPLES`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use frato_geom::{Aabb, Cut, DVec3, Plane};
use frato_io_acis::AcisBody;
use frato_kernel::{MeshQuality, Solid, mesh_brep};

/// What became of a body.
enum Outcome {
    Exact(f64),
    /// Faces or lines that are meant to be a surface or lines.
    Open(&'static str),
    /// A closed body that can only be shown.
    MeshOnly(String),
    Failed(String),
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if files.is_empty() {
        let root = std::env::var_os("FRATOCAD_SAMPLES").ok_or("name a file")?;
        find(Path::new(&root), &mut files)?;
    }
    for (number, file) in files.iter().enumerate() {
        let bytes = std::fs::read(file)?;
        let start = Instant::now();
        let model = frato_io_acis::read(&bytes)?;
        let reading = start.elapsed();
        println!(
            "file {number}: {} bytes, {} bodies, 1 unit is {} mm, tolerance {} mm, read in {reading:.0?}",
            bytes.len(),
            model.bodies.len(),
            model.scale,
            model.tolerance,
        );
        for note in &model.notes {
            println!("  {}", note.en);
        }
        survey(&model.bodies);
    }
    Ok(())
}

fn survey(bodies: &[AcisBody]) {
    let start = Instant::now();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let outcomes: Vec<(Outcome, Duration)> = std::thread::scope(|scope| {
        let size = bodies.len().div_ceil(threads).max(1);
        let workers: Vec<_> = bodies
            .chunks(size)
            .map(|part| scope.spawn(|| part.iter().map(timed).collect::<Vec<_>>()))
            .collect();
        let done = workers.into_iter().filter_map(|worker| worker.join().ok());
        done.flatten().collect()
    });
    let took = start.elapsed();
    let mut rows = BTreeMap::<String, usize>::new();
    let mut volume = 0.0;
    for (outcome, _) in &outcomes {
        let row = match outcome {
            Outcome::Exact(own) => {
                volume += own;
                "exact solid".to_owned()
            }
            Outcome::Open(what) => (*what).to_owned(),
            Outcome::MeshOnly(why) => format!("mesh only: {why}"),
            Outcome::Failed(why) => format!("failed: {why}"),
        };
        *rows.entry(row).or_default() += 1;
    }
    for (row, count) in rows {
        println!("  {count:5}  {row}");
    }
    let mut notes = BTreeMap::<&str, usize>::new();
    for note in bodies.iter().flat_map(|body| &body.notes) {
        *notes.entry(&note.en).or_default() += 1;
    }
    for (note, count) in notes {
        println!("  {count:5}  note: {note}");
    }
    let numbered = bodies.iter().filter(|body| body.id.is_some()).count();
    let coloured = bodies.iter().filter(|body| body.colour.is_some()).count();
    let slowest = outcomes.iter().map(|(_, time)| *time).max();
    println!(
        "  {numbered} with a database number, {coloured} with a colour, {:.6} m3 in all; {took:.1?}, slowest body {:.0?}",
        volume / 1e9,
        slowest.unwrap_or_default(),
    );
}

fn timed(body: &AcisBody) -> (Outcome, Duration) {
    let start = Instant::now();
    (outcome(body), start.elapsed())
}

fn outcome(body: &AcisBody) -> Outcome {
    let shown = || match mesh_brep(&body.brep, MeshQuality::Display) {
        Ok(skin) => match skin.missing.first() {
            None => Ok(skin.mesh),
            Some((_, why)) => Err(format!("{} faces, {why}", skin.missing.len())),
        },
        Err(why) => Err(why.to_string()),
    };
    if !body.brep.is_closed() {
        return match shown() {
            Ok(mesh) if !mesh.triangles.is_empty() => Outcome::Open("open surface"),
            Ok(mesh) if !mesh.edges.is_empty() => Outcome::Open("lines"),
            Ok(_) if body.brep.vertices.len() == 1 => Outcome::Open("point"),
            Ok(_) => Outcome::Failed("nothing in it".into()),
            Err(why) => Outcome::Failed(why),
        };
    }
    match proof(body) {
        Ok(volume) => Outcome::Exact(volume),
        Err(why) => match shown() {
            Ok(_) => Outcome::MeshOnly(why),
            Err(also) => Outcome::Failed(format!("{why}; {also}")),
        },
    }
}

/// The volume of a solid that passes every test here.
fn proof(body: &AcisBody) -> Result<f64, String> {
    let solid = Solid::from_brep(&body.brep).map_err(|error| error.to_string())?;
    let text = |error: frato_kernel::KernelError| error.to_string();
    solid.check().map_err(text)?;
    let volume = solid.volume().map_err(text)?;
    if volume <= 0.0 {
        return Err("the volume is not positive".into());
    }
    let mesh = solid.mesh(MeshQuality::Export).map_err(text)?;
    let meshed = mesh.enclosed_volume();
    if (meshed / volume - 1.0).abs() > 0.02 {
        return Err("the mesh has another volume".into());
    }
    let bounds = solid.bounds().map_err(text)?;
    let stated = body.brep.bounds().ok_or("no points")?;
    // The stated box comes from points on the edges; no body here bulges out between them.
    let slack = bounds.size().length() / 500.0 + 0.01;
    let far = |a: &Aabb, b: &Aabb| {
        (a.min - b.min)
            .abs()
            .max((a.max - b.max).abs())
            .max_element()
    };
    if far(&bounds, &stated) > slack {
        return Err("the solid is not where its corners are".into());
    }
    // It can be worked on: the parts on both sides of a plane across it make up the whole.
    let size = bounds.size();
    let across = DVec3::AXES
        .into_iter()
        .max_by(|a, b| size.dot(*a).total_cmp(&size.dot(*b)))
        .unwrap_or(DVec3::X);
    let mut parts = 0.0;
    for away in [across, -across] {
        let plane = Plane::new(bounds.min + bounds.size() * 0.4, away);
        let cut = [Cut::Trim(plane.map_err(|error| error.to_string())?)];
        let part = solid.cut(&cut).and_then(|part| part.volume());
        parts += part.map_err(|error| format!("cutting it: {error}"))?;
    }
    if (parts / volume - 1.0).abs() > 1e-6 {
        return Err("its two parts have another volume".into());
    }
    Ok(volume)
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("sab"))
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(())
}
