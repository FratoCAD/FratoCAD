//! Reads a DXF file and writes the plan as a PNG, so that a person (or a test run) can look at it.
//!
//! ```text
//! cargo run --release -p frato-io-dxf --example plan_png -- plan.dxf plan.png [width]
//! cargo run --release -p frato-io-dxf --example plan_png -- synthetic 20 big.png
//! ```
//!
//! `synthetic <megabytes>` writes a DXF file of about that size (lines, polylines with arcs,
//! circles, texts) into memory and reads it, to time the reader.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::expect_used)]

mod draw;

use std::fmt::Write as _;
use std::time::Instant;

use frato_io_dxf::{Options, Shape, read_dxf};

fn synthetic(megabytes: usize) -> Vec<u8> {
    let mut s = String::new();
    s.push_str("  0\nSECTION\n  2\nHEADER\n  9\n$ACADVER\n  1\nAC1027\n  9\n$INSUNITS\n 70\n4\n  0\nENDSEC\n");
    s.push_str("  0\nSECTION\n  2\nENTITIES\n");
    let mut i: u64 = 0;
    while s.len() < megabytes * 1_000_000 {
        let x = (i % 400) as f64 * 250.0;
        let y = (i / 400 % 400) as f64 * 250.0;
        let layer = format!("L{}", i % 12);
        match i % 4 {
            0 => {
                let _ = write!(
                    s,
                    "  0\nLINE\n  5\n{i:X}\n  8\n{layer}\n 10\n{x}\n 20\n{y}\n 30\n0.0\n 11\n{}\n 21\n{}\n 31\n0.0\n",
                    x + 200.0,
                    y + 100.0
                );
            }
            1 => {
                let _ = write!(
                    s,
                    "  0\nLWPOLYLINE\n  5\n{i:X}\n  8\n{layer}\n 90\n4\n 70\n1\n 10\n{x}\n 20\n{y}\n 10\n{}\n 20\n{y}\n 42\n0.4\n 10\n{}\n 20\n{}\n 10\n{x}\n 20\n{}\n",
                    x + 180.0,
                    x + 180.0,
                    y + 120.0,
                    y + 120.0
                );
            }
            2 => {
                let _ = write!(
                    s,
                    "  0\nCIRCLE\n  5\n{i:X}\n  8\n{layer}\n 10\n{x}\n 20\n{y}\n 30\n0.0\n 40\n60.0\n"
                );
            }
            _ => {
                let _ = write!(
                    s,
                    "  0\nTEXT\n  5\n{i:X}\n  8\n{layer}\n 10\n{x}\n 20\n{y}\n 30\n0.0\n 40\n20.0\n  1\nPos {i}\n"
                );
            }
        }
        i += 1;
    }
    s.push_str("  0\nENDSEC\n  0\nEOF\n");
    s.into_bytes()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (bytes, out, width) = if args.first().map(String::as_str) == Some("synthetic") {
        let mb: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
        let t = Instant::now();
        let b = synthetic(mb);
        println!(
            "synthetic file: {} bytes written in {:?}",
            b.len(),
            t.elapsed()
        );
        (b, args.get(2).cloned(), 1600)
    } else {
        let Some(path) = args.first() else {
            eprintln!(
                "usage: plan_png <file.dxf> [out.png] [width]  |  plan_png synthetic <MB> [out.png]"
            );
            return;
        };
        (
            std::fs::read(path).expect("cannot read file"),
            args.get(1).cloned(),
            args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1600),
        )
    };

    let t = Instant::now();
    let drawing = match read_dxf(&bytes, &Options::default()) {
        Ok(d) => d,
        Err(e) => {
            println!("error: {e}");
            return;
        }
    };
    let took = t.elapsed();
    println!(
        "read {} bytes in {:?}: version {} ({}), {} layers, {} elements, unit {:?} ({:?}), offset {:?}",
        bytes.len(),
        took,
        drawing.version,
        drawing.version_name(),
        drawing.layers.len(),
        drawing.entities.len(),
        drawing.units.used,
        drawing.units.basis,
        drawing.layers.first().map(|layer| layer.offset)
    );
    if let Some(w) = &drawing.units.warning {
        println!("unit: {}", w.en);
    }
    for n in &drawing.notes {
        println!("note: {}", n.en);
    }
    if std::env::var_os("FRATO_DXF_TEXTS").is_some() {
        for e in &drawing.entities {
            if let Shape::Text(t) = &e.shape {
                println!(
                    "text {:?} at {:?} h={} rot={:.3} {:?}",
                    t.content, t.position, t.height, t.rotation, t.anchor
                );
            }
        }
    }
    let Some((lo, hi)) = drawing.extents else {
        println!("nothing to draw");
        return;
    };
    println!("extents {lo:?} .. {hi:?}");
    let Some(out) = out else { return };
    let t = Instant::now();
    draw::write_png(&drawing, |_, p| Some((p.x, p.y)), width, None, &out);
    println!("drawn and written in {:?}", t.elapsed());
}
