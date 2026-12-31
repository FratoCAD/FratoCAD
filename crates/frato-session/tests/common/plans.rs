//! A DXF plan written as text, for the tests of plans.
#![allow(dead_code)]

use std::fmt::Write;

pub struct Dxf {
    text: String,
    layers: Vec<(&'static str, i32, bool)>,
    body: String,
}

impl Dxf {
    /// `unit` is `$INSUNITS` (4 millimetres, 6 metres), none leaves it out; `layers` are name,
    /// colour index and whether the layer is switched on.
    pub fn new(unit: Option<i32>, layers: &[(&'static str, i32, bool)]) -> Self {
        let mut text = String::new();
        if let Some(unit) = unit {
            let _ = write!(
                text,
                "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{unit}\n0\nENDSEC\n"
            );
        }
        Self {
            text,
            layers: layers.to_vec(),
            body: String::new(),
        }
    }

    pub fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let _ = write!(
            self.body,
            "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
            a.0, a.1, b.0, b.1
        );
        self
    }

    pub fn polyline(&mut self, layer: &str, closed: bool, points: &[(f64, f64)]) -> &mut Self {
        let _ = write!(
            self.body,
            "0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n{}\n",
            points.len(),
            i32::from(closed)
        );
        for (x, y) in points {
            let _ = write!(self.body, "10\n{x}\n20\n{y}\n");
        }
        self
    }

    pub fn text(&mut self, layer: &str, at: (f64, f64), height: f64, content: &str) -> &mut Self {
        let _ = write!(
            self.body,
            "0\nTEXT\n8\n{layer}\n10\n{}\n20\n{}\n30\n0\n40\n{height}\n1\n{content}\n",
            at.0, at.1
        );
        self
    }

    pub fn finish(&self) -> String {
        let mut out = self.text.clone();
        let _ = write!(
            out,
            "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n{}\n",
            self.layers.len()
        );
        for (name, colour, on) in &self.layers {
            let flags = if *on { 0 } else { 1 };
            let _ = write!(
                out,
                "0\nLAYER\n2\n{name}\n70\n{flags}\n62\n{colour}\n6\nCONTINUOUS\n"
            );
        }
        let _ = write!(
            out,
            "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            self.body
        );
        out
    }
}

/// The house plan of the tests, in millimetres:
///
/// - `A-WALL` (white): the outer walls, 6000 x 8000, a closed polyline, and a partition line.
/// - `A-SLAB` (red): a slab 5000 x 6000 from (500, 500), four loose lines, with a hole of 1000 x 800
///   at (2000, 1500).
/// - `A-TERRACE` (blue): a terrace of 2000 x 1000 at (6200, 500).
/// - `A-TEXT`: one text. `A-OFF` is switched off and has one line.
pub fn house() -> String {
    let mut dxf = Dxf::new(
        Some(4),
        &[
            ("A-WALL", 7, true),
            ("A-SLAB", 1, true),
            ("A-TERRACE", 5, true),
            ("A-TEXT", 3, true),
            ("A-OFF", 2, false),
        ],
    );
    dxf.polyline(
        "A-WALL",
        true,
        &[(0.0, 0.0), (6000.0, 0.0), (6000.0, 8000.0), (0.0, 8000.0)],
    );
    dxf.line("A-WALL", (3000.0, 0.0), (3000.0, 8000.0));
    dxf.line("A-SLAB", (500.0, 500.0), (5500.0, 500.0));
    dxf.line("A-SLAB", (5500.0, 500.0), (5500.0, 6500.0));
    dxf.line("A-SLAB", (5500.0, 6500.0), (500.0, 6500.0));
    dxf.line("A-SLAB", (500.0, 6500.0), (500.0, 500.0));
    dxf.polyline(
        "A-SLAB",
        true,
        &[
            (2000.0, 1500.0),
            (3000.0, 1500.0),
            (3000.0, 2300.0),
            (2000.0, 2300.0),
        ],
    );
    dxf.polyline(
        "A-TERRACE",
        true,
        &[
            (6200.0, 500.0),
            (8200.0, 500.0),
            (8200.0, 1500.0),
            (6200.0, 1500.0),
        ],
    );
    dxf.text("A-TEXT", (1000.0, 1000.0), 200.0, "Küche");
    dxf.line("A-OFF", (0.0, 9000.0), (6000.0, 9000.0));
    dxf.finish()
}
