//! The outer shell: up to cadwork 23 the file is the drawing itself, later it is a zip archive
//! with the drawing, a preview picture and a database that says nothing about the drawing.

use std::borrow::Cow;

use frato_io_cadwork::CadworkError;
use frato_io_cadwork::archive::Archive;

use crate::Limits;
use crate::error::{Limit, PlanError, Result};

const DRAWING: &str = "CONTENT_2D.BIN";
/// The picture of 200 x 200 pixels, as older files have it; the other is larger.
const PREVIEWS: [&str; 2] = ["PNG2.PNG", "PNG3.PNG"];
const MAX_PREVIEW: u64 = 16 * 1024 * 1024;

pub(crate) struct Content<'a> {
    /// The stream with the drawing, in one of two forms, see [`crate::records`] and
    /// [`crate::sections`].
    pub(crate) drawing: Cow<'a, [u8]>,
    pub(crate) preview: Option<Vec<u8>>,
}

pub(crate) fn open<'a>(bytes: &'a [u8], limits: &Limits) -> Result<Content<'a>> {
    if bytes.len() as u64 > limits.max_bytes {
        return Err(PlanError::Limit(Limit::Bytes));
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Ok(Content {
            drawing: Cow::Borrowed(bytes),
            preview: None,
        });
    }
    let refused = |error| match error {
        CadworkError::TooLarge(_) => PlanError::Limit(Limit::Bytes),
        CadworkError::Locked => PlanError::Locked,
        _ => PlanError::Damaged {
            offset: 0,
            what: "zip archive",
        },
    };
    let mut archive = Archive::open(bytes).map_err(refused)?;
    let drawing = archive.entry(DRAWING, limits.max_bytes).map_err(refused)?;
    let drawing = drawing.ok_or(PlanError::Archive)?;
    // A plan without a readable picture is still a plan.
    let preview = PREVIEWS.into_iter().find_map(|name| {
        let picture = archive.entry(name, MAX_PREVIEW).ok().flatten();
        picture.filter(|picture| is_png(picture))
    });
    Ok(Content {
        drawing: Cow::Owned(drawing),
        preview,
    })
}

pub(crate) fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}
