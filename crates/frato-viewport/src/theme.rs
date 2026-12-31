//! Colours of the viewport. The application chooses them; they are FratoCAD's own.

use crate::axes::AxisColours;

/// Display colour as sRGB bytes.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub background_top: Rgb,
    pub background_bottom: Rgb,
    /// Edges of items. In shaded pictures a small share of the colour of the item is mixed in.
    pub edge: Rgb,
    pub grid_minor: Rgb,
    pub grid_major: Rgb,
    pub axis_x: Rgb,
    pub axis_y: Rgb,
    pub axis_z: Rgb,
    /// The length, the width and the height of the chosen part.
    pub part_axes: [Rgb; 3],
    pub selection: Rgb,
    pub hover: Rgb,
    /// Highlight of findings and their markers.
    pub finding: Rgb,
    /// Highlight of what belongs to the selection.
    pub partner: Rgb,
    /// Mixed into the colour of a material where the section fills it, and for the lines there. A light and a
    /// dark one, so that the lines can be seen on every material.
    pub cut: Rgb,
    pub cut_line: Rgb,
    pub aid: Rgb,
    /// The axes of the building grid.
    pub grid_axis: Rgb,
    pub plan: Rgb,
    pub dimension: Rgb,
    /// Weights the headlight against the sky light; the light theme is a little brighter.
    pub light: bool,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            background_top: [0x20, 0x26, 0x2d],
            background_bottom: [0x12, 0x15, 0x19],
            edge: [0x0b, 0x0d, 0x10],
            grid_minor: [0x5a, 0x66, 0x73],
            grid_major: [0x8a, 0x99, 0xa8],
            axis_x: [0xe0, 0x5a, 0x4f],
            axis_y: [0x6a, 0xc0, 0x6a],
            axis_z: [0x5a, 0x9c, 0xe8],
            part_axes: [[0xff, 0xd8, 0x4a], [0x6a, 0xa8, 0xff], [0x2f, 0xa8, 0x66]],
            selection: [0xff, 0xb3, 0x1a],
            hover: [0x3d, 0xd6, 0xc6],
            finding: [0xf2, 0x55, 0x6b],
            partner: [0x9d, 0x8c, 0xf0],
            cut: [0xa4, 0xa0, 0x9a],
            cut_line: [0x12, 0x10, 0x0e],
            aid: [0xc9, 0x8b, 0xd6],
            grid_axis: [0xd0, 0x7a, 0x5c],
            plan: [0x93, 0xa1, 0xb0],
            dimension: [0xe4, 0xe9, 0xee],
            light: false,
        }
    }

    pub fn light() -> Self {
        Self {
            background_top: [0xf7, 0xf6, 0xf2],
            background_bottom: [0xd9, 0xdd, 0xe0],
            edge: [0x2a, 0x2e, 0x33],
            grid_minor: [0x9a, 0xa3, 0xad],
            grid_major: [0x5e, 0x6a, 0x77],
            axis_x: [0xc8, 0x3a, 0x30],
            axis_y: [0x2f, 0x9a, 0x3f],
            axis_z: [0x2a, 0x6c, 0xc8],
            part_axes: [[0x9a, 0x74, 0x00], [0x1f, 0x5f, 0xd0], [0x00, 0x60, 0x3a]],
            selection: [0xe0, 0x6a, 0x00],
            hover: [0x00, 0x96, 0x8a],
            finding: [0xd0, 0x21, 0x3e],
            partner: [0x6a, 0x55, 0xd0],
            cut: [0xf9, 0xfa, 0xf2],
            cut_line: [0x50, 0x4c, 0x48],
            aid: [0x9a, 0x3f, 0xae],
            grid_axis: [0xb2, 0x4c, 0x2a],
            plan: [0x6b, 0x78, 0x86],
            dimension: [0x1d, 0x24, 0x2b],
            light: true,
        }
    }

    /// The same colours for what is picked, on white paper with dark lines.
    pub fn on_paper(&self) -> Self {
        Self {
            background_top: [0xff; 3],
            background_bottom: [0xff; 3],
            edge: [0x14, 0x16, 0x18],
            selection: self.selection,
            hover: self.hover,
            cut: [0xee, 0xec, 0xe8],
            cut_line: [0x00; 3],
            ..Self::light()
        }
        .with_axes(AxisColours::Own(self.axes()))
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}
