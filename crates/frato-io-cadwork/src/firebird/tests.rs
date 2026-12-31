use super::record::unpack;
use super::{Database, DatabaseError, Limits, Value};
use crate::testdb::{
    DELETED, FRAGMENT, INCOMPLETE, Image, OLD_VERSION, PAGE, STREAM, UNFINISHED, blob, blob_id,
    incomplete, pack, put, record,
};

const LENGTH: usize = 72;

/// A row of the table PARTS in its second layout, not packed:
/// ID at 8, NAME at 16, PRICE at 40, CODE at 44, NOTE at 56, SEEN at 64.
fn part(id: i64, name: &str, note: Option<[u8; 8]>) -> Vec<u8> {
    let mut row = vec![0; LENGTH];
    put(&mut row, 8, &id.to_le_bytes());
    put(&mut row, 16, &(name.len() as u16).to_le_bytes());
    put(&mut row, 18, name.as_bytes());
    put(&mut row, 40, &1250_i32.to_le_bytes());
    put(&mut row, 44, b"Gr\xF6\xDFe "); // Windows-1252, filled up with a blank
    match note {
        Some(note) => put(&mut row, 56, &note),
        None => row[0] |= 1 << 4,
    }
    put(&mut row, 64, &60_000_i32.to_le_bytes());
    put(&mut row, 68, &36_000_000_u32.to_le_bytes());
    row
}

/// The table PARTS without rows. It was altered once, so it has two layouts.
fn parts() -> (Image, u16) {
    let mut image = Image::new();
    let table = image.add_table("PARTS");
    for (id, name) in (0..).zip(["ID", "NAME", "PRICE", "CODE", "NOTE", "SEEN"]) {
        image.add_column("PARTS", id, name);
    }
    let id = (19, 0, 8, 0, 8);
    let name = (3, 0, 22, 0x0204, 16); // UTF-8 with a sort order of its own
    image.add_format(table, 1, &[id, name]);
    image.add_format(
        table,
        2,
        &[
            id,
            name,
            (9, 0xFE, 4, 0, 40), // scale -2
            (1, 0, 6, 0, 44),
            (17, 4, 8, 1, 56),
            (16, 0, 8, 0, 64),
        ],
    );
    (image, table)
}

/// Everything a caller can ask for, errors as text.
fn read_all(bytes: &[u8], limits: Limits) -> Result<Vec<String>, DatabaseError> {
    let database = Database::open(bytes, limits)?;
    let mut errors: Vec<String> = database.damage().iter().map(ToString::to_string).collect();
    for table in database.tables() {
        for row in database.rows(table) {
            match row {
                Ok(row) => errors.extend(
                    row.columns()
                        .iter()
                        .filter_map(|column| database.blob(&row, column).err())
                        .map(|error| error.to_string()),
                ),
                Err(error) => errors.push(error.to_string()),
            }
        }
    }
    Ok(errors)
}

#[test]
fn undoes_the_run_length_code() {
    // 3 plain bytes, 5 times "x" (-5 = 0xFB), a zero count as padding.
    let packed = [3, b'a', b'b', b'c', 0xFB, b'x', 0];
    type Case<'a> = (&'a [u8], usize, Option<&'a [u8]>);
    let cases: [Case<'_>; 6] = [
        (&packed, 8, Some(b"abcxxxxx")),
        (&packed, 7, None),
        (&packed, 9, None),
        (&[4, b'a'], 4, None),
        (&[0xFB], 5, None),
        (&[0x80, 7], 128, Some(&[7; 128])),
    ];
    for (packed, length, expected) in cases {
        assert_eq!(unpack(packed, length).as_deref(), expected, "{packed:?}");
    }
}

#[test]
fn reads_rows_of_every_layout_with_their_blobs() {
    let (mut image, table) = parts();

    // A blob in segments: "abc" and "defgh", each behind its length, cut across two pages.
    let stored = *b"\x03\0abc\x05\0defgh";
    let lead = image.pages.len() as u32;
    image.add_blob_page(lead, 0, &stored[..4]);
    image.add_blob_page(lead, 1, &stored[4..]);
    let list = [lead.to_le_bytes(), (lead + 1).to_le_bytes(), [0; 4]].concat();
    let (.., number) = image.add_record(table, &blob(0, 1, lead, 8, &list));
    let row = part(1, "Sparren ä", Some(blob_id(table, number)));
    image.add_record(table, &record(1, 0, 2, &pack(&row)));

    // Written before the table got its other columns; the first layout ends at byte 38.
    let row = &part(2, "alt", None)[..38];
    image.add_record(table, &record(1, 0, 1, &pack(row)));

    // A blob whose pages are listed on two further pages, 200 + 100 + 1 bytes; the row itself is
    // spread over three pieces.
    let lead = image.pages.len() as u32;
    for (sequence, length) in [(0, 200), (1, 100), (2, 1)] {
        image.add_blob_page(lead, sequence, &vec![sequence as u8; length]);
    }
    let first = [lead.to_le_bytes(), (lead + 1).to_le_bytes()].concat();
    let first = image.add_blob_page(lead, 0, &first);
    let second = image.add_blob_page(lead, 1, &(lead + 2).to_le_bytes());
    let list = [first.to_le_bytes(), second.to_le_bytes()].concat();
    let (.., number) = image.add_record(table, &blob(STREAM, 2, lead, 301, &list));
    let packed = pack(&part(3, "geteilt", Some(blob_id(table, number))));
    let (page, line, _) = image.add_record(table, &record(1, FRAGMENT, 2, &packed[40..]));
    let middle = incomplete(FRAGMENT, 2, page, line, &packed[9..40]);
    let (page, line, _) = image.add_record(table, &middle);
    image.add_record(table, &incomplete(0, 2, page, line, &packed[..9]));

    for (id, flags) in [(4, DELETED), (5, OLD_VERSION)] {
        let row = pack(&part(id, "weg", None));
        image.add_record(table, &record(1, flags, 2, &row));
    }
    let row = pack(&part(6, "offen", None));
    let (.., unfinished) = image.add_record(table, &record(UNFINISHED, 0, 2, &row));

    let bytes = image.bytes();
    let database = Database::open(&bytes, Limits::default()).unwrap();
    let names: Vec<&str> = database.tables().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "RDB$PAGES",
            "RDB$RELATION_FIELDS",
            "RDB$RELATIONS",
            "RDB$FORMATS",
            "PARTS"
        ]
    );
    let table = database.table("PARTS").unwrap();
    assert_eq!(table.columns.join(" "), "ID NAME PRICE CODE NOTE SEEN");
    let mut rows = database.rows(table);

    let row = rows.next().unwrap().unwrap();
    assert_eq!(row.int("ID"), Some(1));
    assert_eq!(row.text("NAME").as_deref(), Some("Sparren ä"));
    assert_eq!(row.value("PRICE"), Value::Decimal(1250, -2));
    assert_eq!(row.text("CODE").as_deref(), Some("Größe"));
    assert_eq!(row.value("SEEN"), Value::Timestamp(60_000, 36_000_000));
    assert_eq!(row.value("NO_SUCH_COLUMN"), Value::Null);
    let note = database.blob_text(&row, "NOTE").unwrap();
    assert_eq!(note.as_deref(), Some("abcdefgh"));

    let row = rows.next().unwrap().unwrap();
    assert_eq!(row.text("NAME").as_deref(), Some("alt"));
    assert_eq!(row.value("PRICE"), Value::Null);

    let row = rows.next().unwrap().unwrap();
    assert_eq!(row.text("NAME").as_deref(), Some("geteilt"));
    assert_eq!(row.value("SEEN"), Value::Timestamp(60_000, 36_000_000));
    let note = database.blob(&row, "NOTE").unwrap().unwrap();
    assert_eq!(note, [vec![0; 200], vec![1; 100], vec![2]].concat());

    let error = rows.next().unwrap().unwrap_err();
    let record = unfinished;
    assert_eq!(error, DatabaseError::Uncommitted { record });
    assert!(rows.next().is_none());
}

/// Damage to the file, and what must be said about it. Nothing may crash or hang.
#[test]
fn hostile_references_and_sizes_end_in_an_error() {
    type Change = fn(&mut Image, u16);
    let cases: [(&str, Change, &str); 12] = [
        (
            "a pointer page followed by its own copy",
            |image, table| {
                let own = image.pages.len() as u32;
                let page = image.pointer_page(table);
                let list = page.clone();
                put(page, 20, &own.to_le_bytes());
                image.pages.push(list);
            },
            "is not the next pointer page",
        ),
        (
            "a data page that is listed twice",
            |image, table| {
                let page = image.pointer_page(table);
                put(page, 24, &2_u16.to_le_bytes());
                page.copy_within(32..36, 36);
            },
            "is not the listed data page",
        ),
        (
            "a page behind the end of the file",
            |image, table| {
                put(
                    image.pointer_page(table),
                    32,
                    &0xFFFF_FFF0_u32.to_le_bytes(),
                )
            },
            "lies outside the file",
        ),
        (
            "a data page of another type",
            |image, table| put(image.pointer_page(table), 32, &1_u32.to_le_bytes()),
            "has an unexpected type",
        ),
        (
            "a fragment that continues in itself",
            |image, table| {
                let (page, line, _) = image.add_record(table, &incomplete(FRAGMENT, 2, 0, 0, &[]));
                let own = incomplete(FRAGMENT, 2, page, line, &[]);
                let slots = &mut image.pages[page as usize];
                let at = 24 + 4 * usize::from(line);
                let start = u16::from_le_bytes([slots[at], slots[at + 1]]);
                put(slots, start.into(), &own);
                image.add_record(table, &incomplete(0, 2, page, line, &[]));
            },
            "fragments of one record",
        ),
        (
            "a row that continues in a whole row",
            |image, table| {
                let row = record(1, 0, 2, &pack(&part(7, "", None)));
                let (page, line, _) = image.add_record(table, &row);
                image.add_record(table, &incomplete(0, 2, page, line, &[]));
            },
            "has lost a fragment",
        ),
        (
            "a row that unpacks to 32 kB",
            |image, table| {
                let bomb = [0x81, 0].repeat(256);
                image.add_record(table, &record(1, 0, 2, &bomb));
            },
            "does not unpack to its format",
        ),
        (
            "a row in a layout nobody described",
            |image, table| {
                image.add_record(table, &record(1, 0, 3, &[]));
            },
            "has an unknown format",
        ),
        (
            "a layout that is longer than any record",
            |image, table| image.add_format(table, 3, &[(19, 0, 8, 0, 0xFFFF_FFFC)]),
            "holds a broken record format",
        ),
        (
            "a blob that is longer than the file",
            |image, table| {
                let (.., number) = image.add_record(table, &blob(STREAM, 0, 0, 1 << 30, b"x"));
                let row = part(7, "", Some(blob_id(table, number)));
                image.add_record(table, &record(1, 0, 2, &pack(&row)));
            },
            "has an impossible length",
        ),
        (
            "a blob that uses one page twice",
            |image, table| {
                let page = image.pages.len() as u32;
                image.add_blob_page(page, 0, &[1; 500]);
                let list = [page.to_le_bytes(); 2].concat();
                let (.., number) = image.add_record(table, &blob(STREAM, 1, page, 1000, &list));
                let row = part(7, "", Some(blob_id(table, number)));
                image.add_record(table, &record(1, 0, 2, &pack(&row)));
            },
            "is not the next page of its blob",
        ),
        (
            "a blob reference to a row",
            |image, table| {
                let row = part(7, "", Some(blob_id(table, 0)));
                image.add_record(table, &record(1, 0, 2, &pack(&row)));
            },
            "is not a blob of this table",
        ),
    ];
    for (name, change, expected) in cases {
        let (mut image, table) = parts();
        let row = record(1, 0, 2, &pack(&part(1, "ganz", None)));
        image.add_record(table, &row);
        change(&mut image, table);
        let errors = match read_all(&image.bytes(), Limits::default()) {
            Ok(errors) => errors,
            Err(error) => vec![error.to_string()],
        };
        assert!(
            errors.len() == 1 && errors[0].contains(expected),
            "{name}: {errors:?}"
        );
    }

    // Another program's file, another version of the structure, and a file cut short.
    let bytes = parts().0.bytes();
    let open = |bytes: &[u8]| Database::open(bytes, Limits::default()).err();
    assert_eq!(open(b"SQLite format 3\0"), Some(DatabaseError::NotFirebird));
    let mut newer = bytes.clone();
    newer[18] = 12;
    assert_eq!(open(&newer), Some(DatabaseError::Version(12, 2)));
    let mut older = bytes.clone();
    older[62] = 0;
    assert_eq!(open(&older), Some(DatabaseError::Version(11, 0)));
    assert!(open(&bytes[..PAGE * 3]).is_some());
}

/// One spoiled record in the description of the tables costs what it describes and nothing else.
#[test]
fn one_bad_record_in_the_schema_does_not_cost_the_file() {
    // The first record of each table: in RDB$PAGES (0) it says where RDB$PAGES itself begins, in
    // RDB$RELATION_FIELDS (5) it names the column of the table OTHER, in RDB$RELATIONS (6) it names
    // RDB$PAGES. In RDB$FORMATS (8) the first is a layout as a blob and the second its row, for
    // OTHER. The fourth record of RDB$PAGES says where RDB$FORMATS begins, the fifth where the
    // transactions are.
    for (table, line) in [(0, 0), (0, 3), (0, 4), (5, 0), (6, 0), (8, 1)] {
        let mut image = Image::new();
        let other = image.add_table("OTHER");
        image.add_column("OTHER", 0, "ID");
        image.add_format(other, 1, &[(19, 0, 8, 0, 8)]);
        let parts = image.add_table("PARTS");
        image.add_column("PARTS", 0, "ID");
        image.add_format(parts, 1, &[(19, 0, 8, 0, 8)]);
        let row = [[0; 8], 5_i64.to_le_bytes()].concat();
        image.add_record(parts, &record(1, 0, 1, &pack(&row)));

        image.spoil(table, line);
        let bytes = image.bytes();
        let database = Database::open(&bytes, Limits::default()).unwrap();
        assert!(!database.damage().is_empty(), "{table} {line}");
        let mut rows = database.rows(database.table("PARTS").unwrap());
        let row = rows.next().unwrap().unwrap();
        assert_eq!(row.int("ID"), Some(5), "{table} {line}");
    }
}

#[test]
fn unpacking_stops_at_the_budget() {
    let (mut image, table) = parts();
    for id in 0..100 {
        let row = pack(&part(id, "", None));
        image.add_record(table, &record(1, 0, 2, &row));
    }
    let bytes = image.bytes();
    // The schema unpacks to 4.9 kB (6 columns of 410 bytes, 5 tables of 450 and little else) and is
    // read twice, once on opening. The rows add 100 times 72 bytes.
    let limits = |max_unpacked| Limits {
        max_unpacked,
        ..Limits::default()
    };
    let all = read_all(&bytes, limits(100_000)).unwrap();
    assert!(all.is_empty(), "{all:?}");
    let some = read_all(&bytes, limits(15_000)).unwrap();
    assert!(some.iter().any(|error| error.contains("unpacked size")));
    assert!(read_all(&bytes, limits(1_000)).is_err());
}

/// Sets every byte that is in use to another value, one at a time. What comes out does not matter, only that the reader
/// returns.
#[test]
fn no_single_wrong_byte_makes_the_reader_crash_or_hang() {
    let (mut image, table) = parts();
    let page = image.pages.len() as u32;
    image.add_blob_page(page, 0, b"abc");
    let (.., number) = image.add_record(table, &blob(STREAM, 1, page, 3, &page.to_le_bytes()));
    let row = pack(&part(1, "ganz", Some(blob_id(table, number))));
    let (page, line, _) = image.add_record(table, &record(1, FRAGMENT, 2, &row[20..]));
    image.add_record(table, &incomplete(INCOMPLETE, 2, page, line, &row[..20]));

    let good = image.bytes();
    assert_eq!(read_all(&good, Limits::default()), Ok(Vec::new()));
    let mut errors = 0;
    // Zeros further down a page are free space.
    let used = (0..good.len()).filter(|&at| good[at] != 0 || at % PAGE < 40);
    for at in used {
        for value in [0xFF, good[at] ^ 1] {
            let mut bad = good.clone();
            bad[at] = value;
            errors += usize::from(read_all(&bad, Limits::default()) != Ok(Vec::new()));
        }
    }
    assert!(errors > 100, "{errors}");
}
