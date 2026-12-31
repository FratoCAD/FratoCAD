//! Reads a cadwork plan and writes it as a PNG, so that a person can look at it.
//!
//! ```text
//! plan_2d_png plan.2d out.png [WIDTH]                      all views at their place on the paper
//! plan_2d_png plan.2d out.png WIDTH paper X0 Y0 X1 Y1      a part of the paper, in millimetres
//! plan_2d_png plan.2d out.png WIDTH VIEW                   one view by its number, in true size
//! plan_2d_png plan.2d out.png preview                      the picture that the file carries
//! ```
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::expect_used)]

#[path = "../../frato-io-dxf/examples/draw/mod.rs"]
mod draw;

use std::time::Instant;

use frato_io_cadwork2d::{Options, read_plan};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, out, rest @ ..] = args.as_slice() else {
        eprintln!(
            "usage: plan_2d_png plan.2d out.png [WIDTH [paper X0 Y0 X1 Y1 | VIEW] | preview]"
        );
        return;
    };
    let bytes = std::fs::read(path).expect("cannot read file");
    let start = Instant::now();
    let plan = match read_plan(&bytes, &Options::default()) {
        Ok(plan) => plan,
        Err(e) => {
            println!("error: {e}");
            return;
        }
    };
    let drawing = &plan.drawing;
    println!(
        "read {} bytes in {:?}: {}, {} elements on {} layers",
        bytes.len(),
        start.elapsed(),
        drawing.version,
        drawing.entities.len(),
        drawing.layers.len()
    );
    for (view, layer) in plan.views.iter().zip(&drawing.layers) {
        println!(
            "view {}: scale {:?}, {} elements, offset {:?}",
            view.number, view.scale, layer.count, layer.offset
        );
    }
    for note in &drawing.notes {
        println!("note: {}", note.en);
    }

    let number = |at: usize| rest.get(at).and_then(|s| s.parse::<f64>().ok());
    let width = number(0).unwrap_or(1600.0) as usize;
    match rest.get(1).map(String::as_str) {
        _ if rest.first().is_some_and(|word| word == "preview") => {
            std::fs::write(out, plan.preview.expect("no preview")).expect("cannot write");
        }
        Some(view) if view != "paper" => {
            let view = view.parse().ok();
            let place = |layer: usize, p: frato_io_dxf::DVec3| {
                (Some(plan.views[layer].number) == view).then_some((p.x, p.y))
            };
            draw::write_png(drawing, place, width, None, out);
        }
        _ => {
            let window = [number(2), number(3), number(4), number(5)];
            let window = window.iter().copied().collect::<Option<Vec<f64>>>();
            let window = window.map(|w| [w[0], w[1], w[2], w[3]]);
            let place = |layer: usize, p: frato_io_dxf::DVec3| {
                let on_paper =
                    (p + drawing.layers[layer].offset) * plan.views[layer].scale.unwrap_or(1.0);
                Some((on_paper.x, on_paper.y))
            };
            draw::write_png(drawing, place, width, window, out);
        }
    }
}
