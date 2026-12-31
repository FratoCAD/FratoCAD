//! The outer shell of a `.3d` file: a zip archive with a database, the solids and a cover sheet.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::archive::Archive;
use crate::error::{CadworkError, Result};
use crate::model::Program;

const DATABASE: &str = "CONTENT_3D.FDB";
const SOLIDS: &str = "CONTENT_3D.SAB";
const COVER: &str = "Project.xml";

/// Largest unpacked size of the database and of the solids.
const MAX_CONTENT: u64 = 2 * 1024 * 1024 * 1024;
const MAX_COVER: u64 = 1024 * 1024;

pub struct Container {
    pub database: Vec<u8>,
    /// The binary solids; `None` if the archive has none.
    pub solids: Option<Vec<u8>>,
    pub program: Option<Program>,
}

pub fn unpack(bytes: &[u8]) -> Result<Container> {
    let mut archive = Archive::open(bytes)?;
    let database = archive
        .entry(DATABASE, MAX_CONTENT)?
        .ok_or(CadworkError::MissingEntry(DATABASE))?;
    let solids = archive.entry(SOLIDS, MAX_CONTENT)?;
    // The cover sheet only names the version; a file without a readable one can still be opened.
    let cover = archive.entry(COVER, MAX_COVER).ok().flatten();
    Ok(Container {
        database,
        solids,
        program: cover.and_then(|xml| program(&xml)),
    })
}

/// The attributes of the first element of the cover sheet.
fn program(xml: &[u8]) -> Option<Program> {
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(root) | Event::Empty(root) => {
                let attribute = |name: &str| {
                    root.try_get_attribute(name)
                        .ok()
                        .flatten()
                        .map(|found| String::from_utf8_lossy(&found.value).into_owned())
                };
                return Some(Program {
                    name: attribute("version")?,
                    build: attribute("version-string").unwrap_or_default(),
                });
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn finds_the_parts_and_refuses_what_is_no_cadwork_file() {
        let cover = br#"<?xml version="1.0"?><!-- c --><Cadwork3D version="V32" version-string="32.0.1.2"><Name/></Cadwork3D>"#;
        let good = archive(&[(DATABASE, b"db"), (SOLIDS, b"sab"), (COVER, cover)]);
        let found = unpack(&good).unwrap();
        assert_eq!(found.database, b"db");
        assert_eq!(found.solids.as_deref(), Some(b"sab".as_slice()));
        let program = found.program.unwrap();
        assert_eq!((&*program.name, &*program.build), ("V32", "32.0.1.2"));

        // A broken cover sheet costs the version, not the file.
        let poor = unpack(&archive(&[(DATABASE, b"db"), (COVER, b"<<<")])).unwrap();
        assert!(poor.solids.is_none() && poor.program.is_none());

        // 65 MiB of zeros pack to about 65 kB: allowed are 64 MiB plus a hundred times that, so
        // it still opens. 80 MiB pack to about 80 kB, and 64 MiB + 7.8 MiB are less than that.
        let zeros = vec![0; 80 * 1024 * 1024];
        let bomb = archive(&[(DATABASE, &zeros)]);
        // The content of the only entry begins behind a header of 30 bytes and the name. A 7 asks
        // for block type 3, which deflate does not have.
        let mut damaged = archive(&[(DATABASE, b"db")]);
        damaged[30 + DATABASE.len()] = 7;
        let mut locked = damaged.clone();
        locked[30] = b'?';
        let cases: [(&[u8], CadworkError); 6] = [
            (&damaged, CadworkError::BrokenEntry(DATABASE)),
            (&locked, CadworkError::Locked),
            (b"", CadworkError::NotAnArchive),
            (b"PK but nothing else", CadworkError::NotAnArchive),
            (
                &archive(&[("a.txt", b"a")]),
                CadworkError::MissingEntry(DATABASE),
            ),
            (&bomb, CadworkError::TooLarge(DATABASE)),
        ];
        for (bytes, expected) in cases {
            assert_eq!(unpack(bytes).err(), Some(expected));
        }
    }
}
