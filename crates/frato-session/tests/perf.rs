#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

//! Timings with large drawings. Run in release:
//! `cargo test -p frato-session --release --test perf -- --ignored --nocapture`

mod common;

use std::time::Instant;

use common::*;
use frato_command::CommandHost;
use frato_io_native::Package;
use serde_json::{Value, json};

/// In ms: what somebody who drags or types takes for at once.
const AT_ONCE: f64 = 200.0;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "timing run, for release builds"]
fn two_thousand_beams() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, fake) = Fake::session();

    // 2000 beams, each made by its own command; every tenth has a joint to its neighbour.
    let start = Instant::now();
    let mut slowest = 0.0_f64;
    let mut ids = Vec::new();
    for i in 0..2000u32 {
        let (x, y) = (f64::from(i % 50) * 400.0, f64::from(i / 50) * 400.0);
        let length = 300.0 + f64::from(i % 7) * 10.0;
        let t = Instant::now();
        ids.push(made(
            &run(
                &mut session,
                "beam.create",
                json!({"start": [x, y, 0.0], "end": [x + length, y, 0.0],
                "width": 80, "height": 120}),
            ),
            "element",
        ));
        slowest = slowest.max(ms(t));
    }
    eprintln!(
        "2000 x beam.create: {:.0} ms in all, slowest {:.2} ms",
        ms(start),
        slowest
    );

    // What a frame pays after a change: poll and scene, without waiting.
    let t = Instant::now();
    let mut frames = 0;
    while session.busy() {
        session.poll();
        let _ = session.scene();
        frames += 1;
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    eprintln!(
        "background work finished after {:.0} ms ({frames} frames polled)",
        ms(t)
    );
    session.wait_idle();
    eprintln!("evaluations: {}", fake.count());

    let t = Instant::now();
    run(
        &mut session,
        "modify.move",
        json!({"elements": [ids[0], ids[1]], "by": [0, 0, 10]}),
    );
    eprintln!("one move command: {:.2} ms", ms(t));

    let t = Instant::now();
    let scene = session.scene();
    eprintln!("scene build ({} items): {:.2} ms", scene.items.len(), ms(t));
    let t = Instant::now();
    for _ in 0..1000 {
        let _ = session.scene();
    }
    eprintln!("scene, unchanged, 1000 calls: {:.2} ms", ms(t));

    // A drag: moves in a row while the frame loop polls.
    let t = Instant::now();
    let mut worst = 0.0_f64;
    for step in 0..50 {
        let begin = Instant::now();
        run(
            &mut session,
            "modify.move",
            json!({"elements": ids.iter().take(500).collect::<Vec<_>>(),
            "by": [1.0, 0.0, 0.0 * f64::from(step)]}),
        );
        session.poll();
        let _ = session.scene();
        worst = worst.max(ms(begin));
    }
    eprintln!(
        "drag of 500 beams, 50 steps: {:.0} ms, worst step {:.2} ms",
        ms(t),
        worst
    );
    session.wait_idle();

    let t = Instant::now();
    run(&mut session, "list.number", json!({}));
    eprintln!("list.number: {:.0} ms", ms(t));
    let t = Instant::now();
    let table = session.list("production", None).unwrap();
    eprintln!("part list ({} rows): {:.0} ms", table.rows.len(), ms(t));
    let t = Instant::now();
    run(
        &mut session,
        "list.export",
        json!({"path": dir.path().join("l.csv")}),
    );
    eprintln!("list.export: {:.0} ms", ms(t));

    let t = Instant::now();
    run(
        &mut session,
        "file.save",
        json!({"path": dir.path().join("big.frato")}),
    );
    eprintln!(
        "file.save: {:.0} ms, {} bytes",
        ms(t),
        std::fs::metadata(dir.path().join("big.frato"))
            .unwrap()
            .len()
    );
    let t = Instant::now();
    run(
        &mut session,
        "file.open",
        json!({"path": dir.path().join("big.frato")}),
    );
    eprintln!("file.open: {:.0} ms", ms(t));
    session.wait_idle();
    eprintln!("evaluations after open: {}", fake.count());

    let t = Instant::now();
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(
        &mut session,
        "modify.copy",
        json!({"by": [0, 0, 1000], "count": 1}),
    );
    eprintln!("copy of 2000 beams: {:.0} ms", ms(t));
    session.wait_idle();
    assert_eq!(session.elements().len(), 4000);
    let t = Instant::now();
    let mut undone = 0;
    while session.execute("edit.undo", &json!({})).is_ok() {
        undone += 1;
    }
    eprintln!("{undone} undo(s) back to the opened file: {:.0} ms", ms(t));
    assert_eq!(session.elements().len(), 2000);
}

#[test]
#[ignore = "timing run, for release builds"]
fn one_change_of_a_house() {
    let (mut session, _) = Fake::session();
    // Outer walls of 12 m by 10 m, two inner walls and a window in every outer wall.
    let corners = [[0, 0], [12_000, 0], [12_000, 10_000], [0, 10_000]];
    let mut lines: Vec<([i32; 2], [i32; 2], &str)> = Vec::new();
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        lines.push((*from, *to, "outer"));
    }
    lines.push(([5000, 0], [5000, 10_000], "inner"));
    lines.push(([5000, 4000], [12_000, 4000], "inner"));
    for ([x0, y0], [x1, y1], build_up) in lines {
        let wall = json!({"start": [x0, y0, 0], "end": [x1, y1, 0], "build_up": build_up});
        run(&mut session, "wall.create", wall);
    }
    for wall in 1..=4 {
        let window = json!({"wall": wall, "position": 1000});
        run(&mut session, "wall.opening", window);
    }
    eprintln!("{} elements", session.elements().len());
    let mut slowest = 0.0_f64;
    for step in 1..=20 {
        let t = Instant::now();
        let height = json!({"height": 2500 + 10 * step, "wall": step % 6 + 1});
        run(&mut session, "wall.edit", height);
        slowest = slowest.max(ms(t));
    }
    eprintln!("one change of the height of a wall: {slowest:.1} ms at most");
    assert!(slowest < AT_ONCE, "{slowest}");
    let t = Instant::now();
    run(&mut session, "wall.frame", json!({"spacing": 500}));
    eprintln!("another spacing for all walls: {:.1} ms", ms(t));

    let t = Instant::now();
    let walls = json!({"elements": elements_of_walls(&session), "height": 2500});
    run(&mut session, "wall.edit", walls);
    eprintln!("another height for all walls: {:.1} ms", ms(t));
    let t = Instant::now();
    run(&mut session, "roof.create", json!({"shape": "hip"}));
    let count = session.constructions()[1].elements.len();
    eprintln!("a hipped roof of {count} timbers: {:.1} ms", ms(t));
    let mut slowest = 0.0_f64;
    for step in 1..=20 {
        let t = Instant::now();
        let pitch = json!({"pitch": 0.6 + 0.01 * f64::from(step)});
        run(&mut session, "roof.edit", pitch);
        slowest = slowest.max(ms(t));
    }
    eprintln!("another pitch: {slowest:.1} ms at most");
    assert!(slowest < AT_ONCE, "{slowest}");
    let t = Instant::now();
    run(&mut session, "roof.frame", json!({"spacing": 600}));
    eprintln!("another spacing for the roof: {:.1} ms", ms(t));
    let t = Instant::now();
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let copies = json!({"by": [30_000, 0, 0], "count": 20});
    run(&mut session, "modify.copy", copies);
    eprintln!("20 copies of the house: {:.1} ms", ms(t));
}

fn elements_of_walls(session: &frato_session::Session) -> Vec<u64> {
    session.constructions().swap_remove(0).elements
}

/// The worst roofs a file can hold, as many as it can hold.
#[test]
#[ignore = "timing run, for release builds"]
fn files_full_of_roofs() {
    let dir = tempfile::tempdir().unwrap();
    // A comb of 49 teeth: 200 corners. And a house so long that it has nearly 5000 timbers.
    let mut comb = vec![[0, 0, 0], [98_000, 0, 0]];
    for tooth in (0..49).rev() {
        let x = 2000 * tooth;
        comb.extend([[x + 1000, 8000, 0], [x + 1000, 5000, 0]]);
        comb.extend(
            [[x, 5000, 0], [x, 8000, 0]]
                .into_iter()
                .take(if tooth > 0 { 2 } else { 0 }),
        );
    }
    comb.push([0, 5000, 0]);
    let long = vec![[0, 0, 0], [900_000, 0, 0], [900_000, 9000, 0], [0, 9000, 0]];
    let none = json!({"overhang": 0, "verge": 0, "height": 2500, "shape": "hip"});
    for (name, outline, more) in [
        ("comb", &comb, json!({"timbers": false})),
        ("comb with timbers", &comb, json!({"timbers": true})),
        ("long", &long, json!({"spacing": 400})),
    ] {
        let (mut session, _) = Fake::session();
        let mut params = none.clone();
        params["outline"] = json!(outline);
        let t = Instant::now();
        let answer = session.execute("roof.create", &params);
        eprintln!("{name}: {:.0} ms, {:?}", ms(t), answer.err());
        let t = Instant::now();
        let answer = session.execute("roof.frame", &more);
        let count = session.elements().len();
        eprintln!(
            "{name}: {:.0} ms, {count} timbers, {:?}",
            ms(t),
            answer.err()
        );
        let path = dir.path().join("many.frato");
        run(&mut session, "file.save", json!({"path": path}));
        let format = newest();
        let mut document = format.load::<Value>(&path).unwrap().package.document;
        let first = document["constructions"][0].clone();
        let many = (1..=1000).map(|n| {
            let mut roof = first.clone();
            roof["id"] = json!(n);
            roof["recipe"]["number"] = json!(n);
            if n > 1 {
                roof["made"] = json!({});
            }
            roof
        });
        document["constructions"] = many.collect();
        format.save(&path, &Package::new(document)).unwrap();
        let t = Instant::now();
        run(&mut session, "file.open", json!({"path": path}));
        let left = session.constructions().len();
        let read = ms(t);
        eprintln!("{name}: 1000 of them read in {read:.0} ms, {left} left");
        // Nobody waits longer without taking the program for dead.
        assert!(read < 60_000.0, "{name}: {read}");
    }
}

/// A frame of 200 timbers with 100 tenons goes from one drawing into another, twenty times.
#[cfg(feature = "kernel")]
#[test]
#[ignore = "timing run, for release builds"]
fn a_part_of_two_hundred_timbers_placed_twenty_times() {
    let kernel = || frato_session::Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let mut from = kernel();
    for i in 0..100 {
        let y = f64::from(i) * 700.0;
        let sill = beam(
            &mut from,
            [0.0, y, 0.0],
            [3000.0 + f64::from(i), y, 0.0],
            120.0,
            120.0,
        );
        let post = beam(
            &mut from,
            [500.0, y, 60.0],
            [500.0, y, 2500.0 + f64::from(i)],
            100.0,
            120.0,
        );
        run(
            &mut from,
            "joint.tenon",
            json!({"guest": post, "host": sill}),
        );
    }
    from.wait_idle();
    let ids: Vec<u64> = from.elements().iter().map(|own| own.id).collect();
    let t = Instant::now();
    run(&mut from, "clipboard.copy", json!({ "elements": ids }));
    eprintln!("clipboard.copy: {:.0} ms", ms(t));
    let mut to = kernel();
    let t = Instant::now();
    to.set_clipboard(&from.clipboard().unwrap()).unwrap();
    eprintln!("read in the other window: {:.0} ms", ms(t));
    let (all, mut worst) = (Instant::now(), 0.0_f64);
    for n in 0..20 {
        let t = Instant::now();
        let place = json!({"to": [n * 5000, 0, 0], "turn": 0.1 * f64::from(n)});
        run(&mut to, "clipboard.paste", place);
        to.poll();
        let _ = to.scene();
        worst = worst.max(ms(t));
    }
    eprintln!("placed 20 times: {:.0} ms, slowest {worst:.0} ms", ms(all));
    to.wait_idle();
    eprintln!("all solids there: {:.0} ms", ms(all));
    assert_eq!((to.elements().len(), to.joints().len()), (4000, 2000));
    assert!(worst < AT_ONCE, "{worst}");
}

#[test]
#[ignore = "timing run, for release builds"]
fn selection_columns_on_twenty_thousand_parts() {
    use cpu_time::ThreadTime;
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("columns.frato");
    run(&mut s, "field.set", json!({"key":"Tag","fill":"{name}"}));
    beam(&mut s, [0.; 3], [3000., 0., 0.], 60., 160.);
    beam(&mut s, [0., 300., 0.], [3000., 300., 0.], 80., 160.);
    run(&mut s, "file.save", json!({"path":path}));
    let format = newest();
    let mut doc = format.load::<Value>(&path).unwrap().package.document;
    // Alternate 60 and 80 wide. The first 2000 leaves form 1000 mixed pairs.
    let pair = doc["model"]["elements"].clone();
    doc["model"]["elements"] = (1..=20_000usize)
        .map(|id| {
            let mut part = pair[(id - 1) % 2][1].clone();
            part["attributes"]["name"] = json!(format!("Post {id}"));
            json!([id, part])
        })
        .collect();
    doc["model"]["next_element"] = json!(20_001);
    doc["assemblies"] = (1..=1000)
        .map(|id| json!({"id":id,"members":[2*id-1,2*id],"joined":true}))
        .collect();
    format.save(&path, &Package::new(doc)).unwrap();
    run(&mut s, "file.open", json!({"path":path}));
    s.wait_idle();
    let draft =
        |widths: Value| json!({"items":[{"how":"add","where":{"kind":["timber"],"width":widths}}]});
    let ticks = [
        draft(json!([{"min":59,"max":61}])),
        draft(json!([{"min":59,"max":61},80])),
    ];
    let begin = ThreadTime::now();
    let first = s.selection_preview(&ticks[0], "field.Tag");
    eprintln!(
        "selection fill and first preview: {:.3} ms CPU",
        begin.elapsed().as_secs_f64() * 1000.
    );
    assert_eq!(first.refusal, None);
    assert_eq!(first.values.len(), 20_000);
    let mut times = Vec::new();
    for i in 1..=30 {
        let tick = ThreadTime::now();
        let p = s.selection_preview(&ticks[i % 2], "field.Tag");
        times.push(tick.elapsed().as_secs_f64() * 1000.);
        // Counts refer to leaves. Joining adds 1000 companions to the narrower preview only.
        let both = i % 2 == 1;
        assert_eq!(
            p.values.iter().map(|v| v.count).sum::<usize>(),
            if both { 20_000 } else { 10_000 }
        );
        assert_eq!(p.selected.len(), if both { 20_000 } else { 11_000 });
    }
    eprintln!(
        "selection ticks (ms CPU): {times:.3?}; average {:.3}",
        times.iter().sum::<f64>() / 30.
    );
    assert!(times.iter().all(|&ms| ms < 100.));
}
