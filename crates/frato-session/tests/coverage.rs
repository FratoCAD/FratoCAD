//! Compare output membership with the actual drawing, not only the reported totals.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{
    Among, Cell, CommandError, CommandHost, ElementKind, PartFilter, coverage::Coverage,
};
use frato_session::{KernelGeometry, Session};
use serde_json::json;

#[test]
fn one_request_is_accounted_for_at_every_exit() {
    let dir = tempfile::tempdir().unwrap();
    let step = dir.path().join("block.step");
    let path = dir.path().join("pair.btlx");
    let drawing = dir.path().join("pair.frato");
    let real = || Session::new(Arc::new(KernelGeometry));
    let mut session = real();
    let s = &mut session;
    let a = beam(s, [0., 0., 0.], [1000., 0., 0.], 80., 120.);
    run(s, "file.export_step", json!({"path":step}));
    let b = beam(s, [0., 500., 0.], [1000., 500., 0.], 80., 120.);
    run(s, "list.number", json!({"start":21}));
    let profile = json!({"start":[0,1000,0],"end":[1000,1000,0],"profile":"IPE 200"});
    let steel = made(&run(s, "beam.steel", profile), "element");
    let block = json!({"path":step,"at":[0,1500,0]});
    run(s, "file.import_step", block);
    let mut parts = s.elements().into_iter();
    let body = parts.find(|e| e.kind == ElementKind::Body).unwrap().id;
    run(s, "edit.attributes", json!({"elements":[body],"name":"F"}));
    let export = "file.export_btlx";
    // At 0.03 degrees the plane has no processing, but the timber still has a place.
    let cut = json!({"elements":[a],"point":[0,0,60],"normal":[0.0005,0,1],"keep":[0,0,0]});
    run(s, "joint.plane_cut", cut);
    let one = run(s, export, json!({"path":path,"elements":[a,steel]}));
    assert_eq!(one.value["parts"], 1);
    assert!(one.notes.iter().any(|n| n.en.contains("Plane cut")));
    let profile = format!("#{steel}");
    assert!(one.notes.iter().any(|n| n.en.contains(&profile)));
    run(s, "edit.undo", json!({}));

    let c = beam(s, [0., 2000., 0.], [1000., 2000., 0.], 80., 120.);
    run(s, "edit.attributes", json!({"elements":[c],"bought":true}));
    for all in [false, true] {
        if all {
            // Turn B about its BTLx reference corner, then reopen with its number.
            let turn = json!({"elements":[b],"centre":[0,580,0],"angle":23_f64.to_radians()});
            run(s, "modify.rotate", turn);
            run(s, "file.save", json!({"path":drawing}));
            *s = real();
            run(s, "file.open", json!({"path":drawing}));
        }
        let both = json!({"path":path,"elements":[a,b,steel,body],"all":all});
        let done = run(s, export, both);
        assert_eq!(done.value["parts"], 2);
        let xml = std::fs::read_to_string(&path).unwrap();
        assert_eq!(xml.matches("<Part ").count(), 1);
        assert!(xml.contains("<Part Count=\"2\"") && xml.contains("SingleMemberNumber=\"21\""));
        assert!(xml.contains(&format!("Name=\"FratoCAD.Elements\" Value=\"E{a},E{b}\"")));
        assert_eq!(xml.matches("<Transformation ").count(), 2);
        // The tall side stands up: the reference line lies one width beyond the start.
        for y in [80, 580] {
            assert!(xml.contains(&format!("<ReferencePoint X=\"0\" Y=\"{y}\" Z=\"0\"")));
        }
        let none = json!({"path":path,"elements":[steel,body],"all":all});
        s.wait_idle();
        let before = s.document();
        let CommandError::Refused(why) = run_err(s, export, none) else {
            panic!()
        };
        assert_eq!(s.document(), before);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
        assert_eq!(done.value["left_out"].as_array().unwrap().len(), 2);
        for id in [steel, body] {
            let tag = format!("#{id}");
            let notes = done.notes.iter();
            let named = notes.filter(|n| n.en.contains(&tag) && n.de.contains(&tag));
            assert_eq!(named.count(), 1);
            assert!(why.en.contains(&tag) && why.de.contains(&tag));
        }
        assert!(!why.en.contains("all=yes") && !why.de.contains("alle=ja"));
        let mut words = done.notes.iter().map(|n| &n.en);
        assert!(!words.any(|n| n.contains("all=yes") || n.contains("no number")));
    }

    // A brings its equal B even after the turn and reopen. Bought C never counts.
    let [svg, plan] = ["sheet.svg", "kept.svg"].map(|file| dir.path().join(file));
    let direct = |ids| json!({"path":svg,"elements":ids,"language":"de"});
    let keep = json!({"parts":[a,c],"language":"de"});
    let read = || std::fs::read_to_string(&svg).unwrap();
    let tag = format!("#{c}");
    let named = |n: &frato_command::Message| {
        assert!(n.en.contains("bought in") && n.de.contains("zugekauft"));
        assert_eq!([&n.en, &n.de].map(|s| s.matches(&tag).count()), [1, 1]);
    };
    for (members, count) in [(json!([a]), ">1<"), (json!([a, b]), ">2<")] {
        *s = real();
        run(s, "file.open", json!({"path":drawing}));
        if count == ">1<" {
            run(s, "edit.attributes", json!({"elements":[b],"bought":true}));
        }
        let done = run(s, "sheet.part", direct(json!([a, c])));
        let sheets = done.value["sheets"].as_array().unwrap();
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0]["elements"], members);
        assert_eq!(done.value["left_out"], json!([]));
        let kept = run(s, "drawing.new", keep.clone());
        assert_eq!(s.drawings().len(), 1);
        run(s, "edit.undo", json!({}));
        assert!(s.drawings().is_empty());
        run(s, "edit.redo", json!({}));
        for out in [done, kept, run(s, "drawing.new", keep.clone())] {
            let mut notes = out.notes.iter().filter(|n| n.en.contains(&tag));
            named(notes.next().unwrap());
            assert!(notes.next().is_none());
        }
        run(s, "drawing.print", json!({"path":plan}));
        for page in [read(), std::fs::read_to_string(&plan).unwrap()] {
            let mut lines = page.lines().skip_while(|line| !line.contains(">Stück<"));
            assert!(lines.nth(1).unwrap().contains(count));
        }
    }
    let both = run(s, "sheet.part", direct(json!([a, b])));
    assert_eq!(both.value["sheets"].as_array().unwrap().len(), 1);
    s.wait_idle();
    let (old, before) = (read(), s.document());
    let only = ("drawing.new", json!({"parts":[c]}));
    for (cmd, args) in [("sheet.part", direct(json!([c]))), only] {
        let CommandError::Refused(why) = run_err(s, cmd, args) else {
            panic!()
        };
        named(&why);
        assert_eq!(s.document(), before);
        assert_eq!(read(), old);
    }

    // Even at 1:200 the panel is 500 mm across, wider than either edge of A4.
    let panel = json!({"origin":[0,3000,0],"length":100_000,"width":100_000,"thickness":18});
    let wide = made(&run(s, "panel.create", panel), "element");
    s.wait_idle();
    let before = s.document();
    let print = json!({"elements":[wide,c],"paper":"a4","path":svg});
    let keep = json!({"parts":[wide,c],"paper":"a4"});
    for (cmd, args) in [("sheet.part", print), ("drawing.new", keep)] {
        let CommandError::Refused(why) = run_err(s, cmd, args) else {
            panic!()
        };
        assert!(why.en.contains("does not fit"), "{why:?}");
        assert!(why.en.contains(". No sheet for"), "{why:?}");
        named(&why);
        assert_eq!(s.document(), before);
        assert_eq!(read(), old);
    }

    // Reopen the turned pair. Each uncut beam is 1000 × 80 × 120 / 10⁹ = 0.0096 m³.
    *s = real();
    run(s, "file.open", json!({"path":drawing}));
    let d = beam(s, [0., 2500., 0.], [1000., 2500., 0.], 80., 120.);
    let aid = json!({"elements":[d],"auxiliary":true,"group":"Aids"});
    run(s, "edit.attributes", aid);
    run(s, "edit.undo", json!({}));
    let before = s.list("production", None).unwrap();
    assert!(before.rows.iter().any(|r| r.elements.contains(&d)));
    run(s, "edit.redo", json!({}));
    run(s, "file.save", json!({"path":drawing}));
    *s = real();
    run(s, "file.open", json!({"path":drawing}));
    // Three examples fit the summary. The fourth aid goes into export details.
    let [e, f, g] = [3000., 3500., 4000.].map(|y| beam(s, [0., y, 0.], [1000., y, 0.], 80., 120.));
    let more = json!({"elements":[e,f,g],"auxiliary":true,"group":"Aids"});
    run(s, "edit.attributes", more);
    run(s, "edit.select", json!({"elements":[a,b,c,d,e,f,g]}));
    let csv = dir.path().join("pair.csv");
    for (parts, among, ids, volume) in [
        ("selected", Among::Selected, vec![a, b], 0.0192),
        ("visible", Among::Visible, vec![a], 0.0096),
    ] {
        if among == Among::Visible {
            let hide = json!({"mode":"hide","elements":[b,steel,body]});
            run(s, "edit.show", hide);
        }
        let only = PartFilter {
            among,
            ..PartFilter::default()
        };
        let table = s.list_of("production", only).unwrap();
        assert_eq!(table.rows.len(), 1);
        let row = &table.rows[0];
        let mut members = row.elements.clone();
        members.sort_unstable();
        assert_eq!(members, ids);
        let at = |key: &str| table.columns.iter().position(|col| col.key == key).unwrap();
        let Cell::Number { value, .. } = row.cells[at("volume")] else {
            panic!()
        };
        assert!((value - volume).abs() < 1e-10);
        let args = json!({"path":csv,"parts":parts,"language":"en"});
        let out = run(s, "list.export", args);
        let text = std::fs::read_to_string(&csv).unwrap();
        let fields = text
            .lines()
            .map(|line| line.split(',').collect::<Vec<_>>())
            .filter(|cells| cells[0].parse::<u64>().is_ok())
            .collect::<Vec<_>>();
        assert_eq!(fields.len(), 1, "{text}");
        assert_eq!(fields[0][0], "21");
        assert_eq!(fields[0][at("count")], ids.len().to_string());
        assert_eq!(fields[0][at("volume")], format!("{volume:.6}"));
        if among == Among::Selected {
            let tag = format!("#{g}");
            let detail = out.details.iter().find(|n| n.en.contains(&tag)).unwrap();
            assert!(detail.de.contains(&tag) && detail.de.contains("Hilfsteil"));
            let mut shown = table.notes.iter().filter(|n| n.en.contains(&tag));
            let note = shown.next().unwrap();
            assert_eq!((&note.en, &note.de), (&detail.en, &detail.de));
            assert!(shown.next().is_none());
        }
        let mut replies = vec![table.notes, out.notes];
        if among == Among::Selected {
            // D alone would make an empty table. Its reason still belongs in the reply.
            let args = json!({"path":csv,"parts":parts,"each":"group"});
            replies.push(run(s, "list.export", args).notes);
        }
        for notes in replies {
            for (id, en, de) in [
                (c, "bought in", "zugekauft"),
                (d, "auxiliary part", "Hilfsteil"),
            ] {
                let tag = format!("#{id}");
                let mut found = notes.iter().filter(|n| n.en.contains(&tag));
                if among == Among::Selected {
                    let note = found.next().unwrap();
                    assert!(note.is_warning && note.en.contains(en) && note.de.contains(de));
                    assert!(note.de.contains(&tag));
                }
                assert!(found.next().is_none());
            }
            assert!(!notes.iter().any(|n| n.en.contains(&format!("#{b}"))));
        }
    }

    // Five of six are left out on purpose: one line with their number, none for each.
    run(s, "edit.attributes", json!({"elements":[a],"group":"One"}));
    let more = [4500., 5000., 5500., 6000.];
    let more = more.map(|y| beam(s, [0., y, 0.], [1000., y, 0.], 80., 120.));
    let [h, i, j, k] = more;
    run(s, "edit.select", json!({"elements":[a,b,h,i,j,k]}));
    let args = json!({"path":csv,"parts":"selected","group":"One","language":"en"});
    let out = run(s, "list.export", args);
    let mut others = out.notes.iter().filter(|n| n.en.contains("another group"));
    assert!(others.next().unwrap().en.contains("+2"));
    assert!(others.next().is_none() && out.details.is_empty());

    // Same total, wrong members: duplicate, foreign, reused or dangling place.
    for next in [(a, 0, 1), (steel, 0, 1), (b, 0, 0), (b, 1, 0)] {
        let asked = Coverage::new([a], [b]);
        assert!(asked.finish::<()>(&[2], [(a, 0, 0), next], []).is_err());
    }
}

/// Ten materials are named, each with the number of its parts. Of twelve, in the order of the alphabet, the last two have 2 + 3 parts, and
/// names that are the same as far as they are shown.
#[test]
fn what_is_not_of_wood_is_named_by_its_materials() {
    let dir = tempfile::tempdir().unwrap();
    let s = &mut Session::new(Arc::new(KernelGeometry));
    beam(s, [0., 0., 0.], [1000., 0., 0.], 80., 120.);
    let mut y = 0.;
    let mut add = |s: &mut Session, name: &str, count: usize| {
        for _ in 0..count {
            y += 500.;
            let id = beam(s, [0., y, 0.], [1000., y, 0.], 80., 120.);
            let own = json!({"elements": [id], "material": format!("Gipsplatte {name}")});
            run(s, "edit.attributes", own);
        }
    };
    let said = |s: &mut Session| {
        let path = dir.path().join("a.btlx");
        let notes = run(s, "file.export_btlx", json!({"path": path})).notes;
        let mut own = notes
            .into_iter()
            .filter(|note| note.en.contains("not of wood"));
        own.next().unwrap()
    };
    for letter in 'A'..='E' {
        add(s, &letter.to_string(), 1 + usize::from(letter == 'B'));
    }
    let five =
        "1 × Gipsplatte A, 2 × Gipsplatte B, 1 × Gipsplatte C, 1 × Gipsplatte D, 1 × Gipsplatte E.";
    assert!(said(s).de.contains(five));
    for letter in 'F'..='J' {
        add(s, &letter.to_string(), 1);
    }
    assert!(said(s).de.contains("1 × Gipsplatte J. Mit"));
    let long = "long ".repeat(12);
    add(s, &format!("{long}11"), 2);
    add(s, &format!("{long}12"), 3);
    let note = said(s);
    assert!(
        note.en
            .contains("1 × Gipsplatte J and 5 parts of 2 more materials."),
        "{note:?}"
    );
    assert!(
        note.de
            .contains("1 × Gipsplatte J und 5 Teile aus 2 weiteren Materialien."),
        "{note:?}"
    );
}

#[test]
fn stock_names_what_never_reaches_production() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stock.csv");
    let mut s = Session::new(Arc::new(KernelGeometry));
    let [a, b] = beams_in_line(&mut s, 0.);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[b],"bought":true}),
    );
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,3000,0],"end":[2000,3000,0],"height":2000,"build_up":"masonry_plastered"}),
    );
    run(&mut s, "edit.select", json!({"elements":[a,b]}));
    for layout in ["order", "material"] {
        for (parts, courses) in [("all", true), ("selected", false)] {
            let out = run(
                &mut s,
                "list.export",
                json!({"path":path,"parts":parts,"layout":layout,"language":"en"}),
            );
            let file = std::fs::read_to_string(&path).unwrap();
            let reply = out.notes.iter().map(|n| n.en.as_str()).collect::<String>();
            for text in [file, reply] {
                // One bought beam; the unselected masonry has a plaster course on either face.
                assert_eq!(text.matches("bought in): 1 (").count(), 1, "{text}");
                assert_eq!(text.contains("solid course): 3 ("), courses, "{text}");
            }
        }
    }
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[a],"material":"C24","name":"Post"}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[b],"material":"GL24h","name":"Brace"}),
    );
    for (from, key, value, expected) in [
        ("material", "only_materials", "C24", false),
        ("order", "only_names", "Post", false),
        ("order", "only_names", "Brace", true),
    ] {
        let name = format!("Only{value}");
        run(
            &mut s,
            "list.layout",
            json!({"name":name,"from":from,(key):value}),
        );
        let out = run(
            &mut s,
            "list.export",
            json!({"path":path,"own":name,"language":"en"}),
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.contains("bought in"), expected, "{text}");
        assert_eq!(
            out.notes.iter().any(|n| n.en.contains("bought in")),
            expected
        );
        assert!(!text.contains("solid course"), "{text}");
    }
    run(
        &mut s,
        "building.mark",
        json!({"elements":[b],"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"wall":1,"mark":"demolished"}),
    );
    for (cmd, layout) in [
        ("list.export", "order"),
        ("list.export", "material"),
        ("list.cutting", ""),
    ] {
        let mut args = json!({"path":path,"language":"en"});
        if !layout.is_empty() {
            args["layout"] = json!(layout);
        }
        let out = run(&mut s, cmd, args);
        let text = out.notes.iter().map(|n| n.en.as_str()).collect::<String>();
        // The bought beam is bought, old or new, as in every other list; all three courses go. One reason for each.
        for reason in ["0 existing, 3 demolished", "bought in): 1 ("] {
            assert_eq!(text.matches(reason).count(), 1, "{text}");
        }
        assert!(!text.contains("solid course"), "{text}");
    }
}

#[test]
fn both_cutting_files_and_replies_explain_missing_stock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.csv");
    let mut s = Session::new(Arc::new(KernelGeometry));
    let [a, b] = beams_in_line(&mut s, 0.);
    let [c, d] = beams_in_line(&mut s, 500.);
    let p = made(
        &run(
            &mut s,
            "panel.create",
            json!({"origin":[0,2000,0],"length":1000,"width":500,"thickness":15,"material":"OSB"}),
        ),
        "element",
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[b],"bought":true}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[c],"auxiliary":true}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":[d],"mark":"existing"}),
    );
    run(&mut s, "edit.select", json!({"elements":[a,b,d,p]}));
    for cmd in ["list.cutting", "list.boards"] {
        for (parts, aid) in [("all", true), ("selected", false)] {
            let out = run(
                &mut s,
                cmd,
                json!({"path":path,"parts":parts,"language":"en"}),
            );
            let file = std::fs::read_to_string(&path).unwrap();
            let reply = out.notes.iter().map(|n| n.en.as_str()).collect::<String>();
            for text in [file, reply] {
                // Both scopes contain one bought and one existing beam; only the full one has the aid.
                assert!(
                    text.contains("bought in") && text.contains("1 existing"),
                    "{text}"
                );
                assert_eq!(text.contains("auxiliary part"), aid, "{text}");
            }
        }
    }
    let wide = made(
        &run(
            &mut s,
            "panel.create",
            json!({"origin":[0,4000,0],"length":1301,"width":600,"thickness":40,"material":"C24"}),
        ),
        "element",
    );
    for ids in [vec![a, wide], vec![a, wide, b]] {
        run(&mut s, "edit.select", json!({"elements":ids}));
        let CommandError::Refused(note) = run_err(
            &mut s,
            "list.boards",
            json!({"path":path,"parts":"selected"}),
        ) else {
            panic!()
        };
        // 600 exceeds the 300 mm limit; a bought beam must not hide that.
        assert!(
            note.en.contains("1 timber") && note.en.contains("wider than 300"),
            "{note:?}"
        );
        assert_eq!(note.en.contains("bought in"), ids.contains(&b));
    }

    // The saw: a window brings frame, casement, handle and pane, the timber-framed wall one field of brick.
    let post = json!({"start":[0,6000,0],"end":[3000,6000,0],"layers":"studs 160 C24"});
    run(&mut s, "wall.create", post);
    let window = json!({"wall":1,"position":1000});
    run(&mut s, "wall.opening", window.clone());
    run(&mut s, "windows.create", window);
    run(
        &mut s,
        "timberwall.create",
        json!({"points":[[0,9000,0],[1800,9000,0]],"height":2300,"post_spacing":2100,"rail_heights":"none","braces":"none","infill":"Lehmstein","infill_thickness":100}),
    );
    let path = dir.path().join("saw.btlx");
    run(
        &mut s,
        "building.mark",
        json!({"elements":[d],"mark":"demolished"}),
    );
    // The role of an auxiliary part does not hide a solid course, here as in the lists.
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,12000,0],"end":[2000,12000,0],"height":2000,"build_up":"masonry_plastered"}),
    );
    let mut parts = s.elements().into_iter();
    let course = parts.find(|e| e.name == "Massivschicht").unwrap().id;
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[course],"auxiliary":true}),
    );
    // Neither these alone nor with demolished ones make a file, and each kind is named.
    let kept = "Not in the file, as in the lists: bought in (1), auxiliary part (1)";
    let gone = "Of the parts for the saw there are only demolished ones here. No BTLx file written. Parts omitted: 0 existing, 1 demolished";
    let beam = s.elements().into_iter().find(|e| e.id == d).unwrap();
    let name = format!("#{d} {}", beam.name).trim_end().to_owned();
    for (ids, whole) in [
        (
            vec![b, c],
            format!("No parts for BTLx. Nothing was written. {kept}."),
        ),
        (
            vec![b, c, d, course],
            format!("{gone} ({name}). {kept}, solid course (1)."),
        ),
    ] {
        let args = json!({"path":path,"elements":ids});
        let CommandError::Refused(why) = run_err(&mut s, "file.export_btlx", args) else {
            panic!()
        };
        assert_eq!(why.en, whole);
        assert!(!path.exists());
    }
    let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    let out = run(
        &mut s,
        "file.export_btlx",
        json!({"path":path,"elements":all}),
    );
    let kept = "Wie in den Listen nicht in der Datei: zugekauft (1), zugekauft für Fenster und Türen (4), zugekaufte Ausfachung (1), Hilfsteil (1).";
    assert!(out.details.iter().any(|n| n.de == kept), "{out:?}");
}
