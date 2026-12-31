#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use frato_command::{Cell, Language, Message};
use frato_geom::{DVec3, Frame, Shape};
use frato_lists::*;
use frato_materials::Materials;

fn bar_part(id: u64, name: &str, material: &str, w: f64, h: f64, len: f64) -> ListItem {
    ListItem::new(PartInput {
        id,
        name: name.into(),
        group: "Dach".into(),
        subgroup: String::new(),
        material: material.into(),
        comment: String::new(),
        profile: String::new(),
        section: Section::Rect {
            width: w,
            height: h,
        },
        length: len,
        blank: Shape::block(Frame::WORLD, DVec3::new(len, w, h)).unwrap(),
        cuts: Vec::new(),
        net_volume: Some(w * h * len),
        part_number: None,
    })
}

fn panel(id: u64) -> ListItem {
    let mut item = bar_part(id, "Platte", "OSB/3", 1250.0, 22.0, 2500.0);
    item.part.section = Section::Panel {
        thickness: 22.0,
        width: 1250.0,
    };
    item
}

/// Two equal rafters, a purlin in C24 and a batten in larch.
fn roof() -> Vec<ListItem> {
    vec![
        bar_part(1, "Sparren", "C24", 60.0, 160.0, 3000.0),
        bar_part(2, "Sparren", "C24", 60.0, 160.0, 3000.0),
        bar_part(3, "Pfette", "C24", 120.0, 200.0, 4000.0),
        bar_part(4, "Latte", "Lärche", 40.0, 60.0, 2500.0),
    ]
}

fn rules() -> OversizeRules {
    OversizeRules::new(vec![OversizeRule {
        matches: RuleMatch {
            material: Some("c24".into()),
            ..RuleMatch::default()
        },
        length: Direction::new(50.0, 250.0),
        ..OversizeRule::default()
    }])
}

fn build(items: &[ListItem], layout: &ListLayout) -> BuiltList {
    let numbers: Vec<PartInput> = items.iter().map(|i| i.part.clone()).collect();
    let numbering = number(&numbers, &NumberingSettings::default()).unwrap();
    let materials = Materials::default();
    let oversize = rules();
    build_list(
        items,
        layout,
        &ListContext {
            numbering: Some(&numbering),
            materials: &materials,
            oversize: &oversize,
            missing_volume: MissingVolume::Gross,
            numbers: &BTreeSet::new(),
            language: Language::German,
        },
    )
    .unwrap()
}

fn column(table: &ListTable, key: &str) -> usize {
    let keys: Vec<&str> = table.columns.iter().map(|c| c.key.as_str()).collect();
    let place = keys.iter().position(|own| *own == key);
    place.unwrap_or_else(|| panic!("no {key} in {keys:?}"))
}

fn num(cell: &Cell) -> f64 {
    match cell {
        Cell::Number { value, .. } => *value,
        Cell::Integer(v) => *v as f64,
        other => panic!("not a number: {other:?}"),
    }
}

fn at(table: &ListTable, row: usize, key: &str) -> Cell {
    table.rows[row].cells[column(table, key)].clone()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn order_size_rounds_up_and_the_first_rule_wins() {
    // (length, oversize, step, expected): 3000 + 50 = 3050 -> next multiple of 250 is 3250;
    // exactly on a multiple stays; one millionth over stays (tolerance); a hundredth over tips;
    // a step of 0 only adds.
    let cases = [
        (3000.0, 50.0, 250.0, 3250.0),
        (3000.0, 0.0, 250.0, 3000.0),
        (3_000.000_000_5, 0.0, 250.0, 3000.0),
        (3000.01, 0.0, 250.0, 3250.0),
        (2999.9, 0.0, 250.0, 3000.0),
        (3000.0, 50.0, 0.0, 3050.0),
    ];
    for (length, oversize, step, expected) in cases {
        assert_eq!(
            Direction::new(oversize, step).apply(length),
            expected,
            "{length} + {oversize} step {step}"
        );
    }
    // Rules: a name pattern first (+100, no step), then the material (+50, step 250), and one with
    // section size 40 x 60 for the batten in any material (40 + 10 = 50 in width, step 8 -> 56).
    let rules = OversizeRules::new(vec![
        OversizeRule {
            matches: RuleMatch {
                name: Some("sp*".into()),
                ..RuleMatch::default()
            },
            length: Direction::new(100.0, 0.0),
            ..OversizeRule::default()
        },
        OversizeRule {
            matches: RuleMatch {
                material: Some("C24".into()),
                ..RuleMatch::default()
            },
            length: Direction::new(50.0, 250.0),
            ..OversizeRule::default()
        },
        OversizeRule {
            matches: RuleMatch {
                width: Some(40.0),
                height: Some(60.0),
                ..RuleMatch::default()
            },
            width: Direction::new(10.0, 8.0),
            ..OversizeRule::default()
        },
    ]);
    let items = roof();
    let size = |i: usize| rules.order_size(&items[i].part);
    assert_eq!((size(0).length, size(0).rule), (3100.0, Some(0)));
    assert_eq!((size(2).length, size(2).rule), (4250.0, Some(1)));
    let batten = size(3);
    assert_eq!(
        (batten.length, batten.width, batten.height),
        (2500.0, Some(56.0), Some(60.0))
    );
    // A rule for one part by its id beats every rule by name: part 0 gets 3000 + 20 = 3020.
    let mut with_part = rules.clone();
    with_part.parts.insert(
        items[0].part.id,
        OversizeRule {
            length: Direction::new(20.0, 0.0),
            ..OversizeRule::default()
        },
    );
    assert_eq!(with_part.order_size(&items[0].part).length, 3020.0);
    assert_eq!(with_part.order_size(&items[2].part).length, 4250.0);
    assert!(
        OversizeRules::new(vec![OversizeRule {
            length: Direction::new(-1.0, 0.0),
            ..OversizeRule::default()
        }])
        .validate()
        .is_err()
    );
}

#[test]
fn order_list_has_subtotals_per_material_and_a_grand_total() {
    let built = build(&roof(), &order_layout());
    let t = &built.table;
    // Rows: C24 60x160 (2 pcs), C24 120x200, subtotal C24, larch 40x60, subtotal larch.
    let kinds: Vec<RowKind> = t.rows.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::Data,
            RowKind::Data,
            RowKind::Subtotal { first: 0, level: 0 },
            RowKind::Data,
            RowKind::Subtotal { first: 3, level: 0 },
        ]
    );
    // Order length 3000 + 50 -> 3250 and 4000 + 50 -> 4250 for C24; larch has no rule.
    // Running metres: 2 * 3.25 = 6.5; 4.25; 2.5. Order volume in m3:
    // 2 * 0.060 * 0.160 * 3.25 = 0.0624; 0.120 * 0.200 * 4.25 = 0.102; 0.040 * 0.060 * 2.5 = 0.006.
    let expect = [
        (0, 3250.0, 2.0, 6.5, 0.0624),
        (1, 4250.0, 1.0, 4.25, 0.102),
        (3, 2500.0, 1.0, 2.5, 0.006),
    ];
    for (row, length, count, metres, volume) in expect {
        assert!(close(num(&at(t, row, "order_length")), length));
        assert!(close(num(&at(t, row, "count")), count));
        assert!(close(num(&at(t, row, "order_running_metres")), metres));
        assert!(close(num(&at(t, row, "order_volume")), volume));
    }
    // The subtotal stands for all rows above it.
    let above: Vec<u64> = (0..2)
        .flat_map(|row| t.rows[row].elements.clone())
        .collect();
    assert_eq!((above.len(), &above), (3, &t.rows[2].elements));
    // Subtotal C24: 3 pieces, 10.75 m, 0.1644 m3. Grand total: 4 pieces, 13.25 m, 0.1704 m3.
    assert!(close(num(&at(t, 2, "count")), 3.0));
    assert!(close(num(&at(t, 2, "order_running_metres")), 10.75));
    assert!(close(num(&at(t, 2, "order_volume")), 0.1644));
    let total = |key: &str| num(&t.totals[column(t, key)]);
    assert!(close(total("count"), 4.0));
    assert!(close(total("order_running_metres"), 13.25));
    assert!(close(total("order_volume"), 0.1704));
}

#[test]
fn production_list_merges_equal_parts_and_reports_what_is_missing() {
    let mut items = roof();
    items.push(panel(5));
    items[3].part.net_volume = None; // batten: gross 40 * 60 * 2500 = 6e6 mm3
    let layout = production_layout();
    let built = build(&items, &layout);
    let t = &built.table;
    // Rafters share number 1 and merge: 2 pieces, 0.0288 m3 each, C24 at 420 kg/m3.
    let rafter = (0..t.rows.len())
        .find(|r| at(t, *r, "name") == Cell::Text("Sparren".into()))
        .unwrap();
    assert!(close(num(&at(t, rafter, "count")), 2.0));
    assert_eq!(t.rows[rafter].elements, [1, 2]);
    assert!(close(num(&at(t, rafter, "volume")), 0.0576));
    assert!(close(num(&at(t, rafter, "weight_each")), 12.096)); // 0.0288 * 420
    assert!(close(num(&at(t, rafter, "weight")), 24.192));
    assert_eq!(t.rows.len(), 4);
    // Larch has 600 kg/m3 in the usual table: 0.006 m3 -> 3.6 kg; OSB 600: 0.06875 m3 -> 41.25 kg.
    assert_eq!(built.missing_volume, [4]);
    assert_eq!(built.unweighed, Unweighed::default());
    let all_weight = 24.192 + 0.096 * 420.0 + 3.6 + 41.25;
    assert!(close(num(&t.totals[column(t, "weight")]), all_weight));
}

#[test]
fn a_part_of_unknown_density_has_no_weight_and_is_counted() {
    let mut layout = production_layout();
    // Without the material nothing but the weight tells the two rows apart.
    let is_shown =
        |field: &ColumnField| !matches!(field, ColumnField::Material | ColumnField::Number);
    layout.columns.retain(|column| is_shown(&column.field));
    let mass = |cell: &Cell| (*cell != Cell::Empty).then(|| num(cell));
    // 60 x 160 x 3000 mm = 0.0288 m3; times 420 = 12.096 kg.
    let one = Some(12.096);
    for (materials, weights, total, parts, unnamed) in [
        (vec!["C24", "Eibe"], vec![one, None], one, 1, 0),
        (vec!["Eibe", "Eibe", ""], vec![None], None, 3, 1),
        (
            vec!["C24", "Fichte C24"],
            vec![Some(24.192)],
            Some(24.192),
            0,
            0,
        ),
    ] {
        let items = materials.iter().zip(1..);
        let items = items.map(|(own, id)| bar_part(id, "Holz", own, 60.0, 160.0, 3000.0));
        let built = build(&items.collect::<Vec<_>>(), &layout);
        let t = &built.table;
        let is_near = |cell: &Cell, wanted: Option<f64>| match (mass(cell), wanted) {
            (Some(is), Some(wanted)) => close(is, wanted),
            (is, wanted) => is == wanted,
        };
        assert_eq!(t.rows.len(), weights.len(), "{materials:?}");
        for (row, wanted) in weights.iter().enumerate() {
            assert!(is_near(&at(t, row, "weight"), *wanted), "{materials:?}");
        }
        assert!(
            is_near(&t.totals[column(t, "weight")], total),
            "{materials:?}"
        );
        let own = &built.unweighed;
        assert_eq!((own.parts, own.without_material), (parts, unnamed));
        assert_eq!(own.materials.contains("Eibe"), parts > 0);
    }
}

/// 12.096 kg of C24 on each floor, and a part of Eibe on the first: only sums that lack it say so, in the file with the
/// number of parts beside the number, for whoever reads it in the number itself.
#[test]
fn a_sum_that_leaves_parts_out_says_so_itself() {
    let mut items = Vec::new();
    for (id, group, material) in [(1, "A", "C24"), (2, "A", "Eibe"), (3, "B", "C24")] {
        let mut item = bar_part(id, "Holz", material, 60.0, 160.0, 3000.0);
        item.part.group = group.into();
        items.push(item);
    }
    let mut layout = production_layout();
    layout.group_by = vec![ColumnField::Group];
    let table = build(&items, &layout).table;
    let sums = |table: &ListTable, key: &str| -> Vec<Cell> {
        let rows = table.rows.iter().filter(|row| row.kind != RowKind::Data);
        let sums = rows.map(|row| &row.cells).chain([&table.totals]);
        sums.map(|cells| cells[column(table, key)].clone())
            .collect()
    };
    let weights: Vec<f64> = sums(&table, "weight").iter().map(num).collect();
    assert!(
        weights
            .iter()
            .zip([12.096, 12.096, 24.192])
            .all(|(a, b)| close(*a, b))
    );
    let lacking = [Cell::Integer(1), Cell::Empty, Cell::Integer(1)];
    assert_eq!(sums(&table, "unweighed"), lacking);
    let read = table.for_reading(Language::German, 1);
    let shown = sums(&read, "weight");
    assert_eq!(shown[0], Cell::Text("mind. 12,1".into()));
    assert!(close(num(&shown[1]), 12.096));
    assert_eq!(shown[2], Cell::Text("mind. 24,2".into()));
    assert!(read.columns.iter().all(|own| own.key != "unweighed"));
    assert!(
        read.rows
            .iter()
            .all(|row| row.cells.len() == read.columns.len())
    );

    // With nothing known there is no sum to say anything of.
    let table = build(&items[1..2], &layout).table;
    assert!(table.columns.iter().all(|own| own.key != "unweighed"));
}

#[test]
fn sorting_filtering_shares_and_attributes() {
    let named = |id: u64, name: &str, supplier: &str| {
        let mut i = bar_part(id, name, "C24", 60.0, 60.0, 1000.0);
        i.attributes.insert("Lieferant".into(), supplier.into());
        i
    };
    let items = vec![
        named(1, "S10", "Huber"),
        named(2, "S2", "Maier"),
        named(3, "S1", ""),
        named(4, "Pfette", "Huber"),
    ];
    let layout = |descending, names: &[&str]| ListLayout {
        columns: vec![
            ColumnSpec::new(ColumnField::Name),
            ColumnSpec::new(ColumnField::Attribute("Lieferant".into())),
            ColumnSpec::new(ColumnField::Count),
            ColumnSpec::new(ColumnField::Share(Box::new(ColumnField::Count))),
        ],
        sort: vec![SortKey {
            field: ColumnField::Name,
            descending,
        }],
        filter: Filter {
            names: names.iter().map(|s| (*s).to_owned()).collect(),
            ..Filter::default()
        },
        grand_total: true,
        ..ListLayout::default()
    };
    let names = |l: &ListLayout| {
        let t = build(&items, l).table;
        (0..t.rows.len())
            .map(|r| match at(&t, r, "name") {
                Cell::Text(s) => s,
                other => panic!("{other:?}"),
            })
            .collect::<Vec<_>>()
    };
    // Digit runs compare as numbers: S1, S2, S10.
    assert_eq!(names(&layout(false, &["s*"])), ["S1", "S2", "S10"]);
    assert_eq!(names(&layout(true, &["s*"])), ["S10", "S2", "S1"]);
    assert_eq!(names(&layout(false, &[])), ["Pfette", "S1", "S2", "S10"]);
    let t = build(&items, &layout(false, &["s*"])).table;
    assert_eq!(at(&t, 0, "attr:Lieferant"), Cell::Empty);
    assert_eq!(at(&t, 1, "attr:Lieferant"), Cell::Text("Maier".into()));
    // Three pieces of three: one third each, 100 percent in total.
    assert!(close(num(&at(&t, 0, "share:count")), 100.0 / 3.0));
    assert!(close(num(&t.totals[column(&t, "share:count")]), 100.0));
}

#[test]
fn layouts_keep_unknown_keys_and_refuse_wrong_units() {
    let text = r#"{
        "id": "mine", "name_de": "Meine", "name_en": "Mine", "future_option": {"a": [1, 2]},
        "columns": [
            {"field": "name"},
            {"field": "length", "unit": "cm", "decimals": 2, "color": "red"},
            {"field": "from_the_future", "unit": "furlong", "decimals": 40, "label_de": "Neu"}
        ],
        "sort": [{"field": "length", "descending": true}],
        "merge_equal": true
    }"#;
    let layout = ListLayout::from_json(text.as_bytes()).unwrap();
    assert_eq!(layout.extra["future_option"]["a"][1], 2);
    assert_eq!(layout.columns[1].extra["color"], "red");
    assert_eq!(
        layout.columns[2].field,
        ColumnField::Unknown("from_the_future".into())
    );
    let again = layout.to_json().unwrap();
    assert_eq!(ListLayout::from_json(&again).unwrap(), layout);
    let again: serde_json::Value = serde_json::from_slice(&again).unwrap();
    let later = &again["columns"][2];
    assert_eq!(
        (&later["unit"], &later["decimals"], &later["label_de"]),
        (&"furlong".into(), &40.into(), &"Neu".into())
    );
    // 3000 mm shown in cm with two decimals; the unknown column is empty.
    let t = build(&roof(), &layout).table;
    assert_eq!(
        t.rows[0].cells[1],
        Cell::Number {
            value: 400.0,
            decimals: 2
        }
    );
    assert_eq!(t.rows[0].cells[2], Cell::Empty);
    for bad in [
        r#"{"columns": [{"field": "length", "unit": "kg"}]}"#,
        r#"{"columns": [{"field": "name", "unit": "mm"}]}"#,
        r#"{"columns": [{"field": "length", "decimals": 12}]}"#,
        r#"{"columns": []}"#,
        "not json",
    ] {
        assert!(ListLayout::from_json(bad.as_bytes()).is_err(), "{bad}");
    }
    // The built-in layouts are valid and have the ids the commands name.
    let ids: Vec<String> = builtin_layouts().into_iter().map(|l| l.id).collect();
    assert_eq!(ids, ["production", "order", "sheets", "material"]);
    assert!(builtin_layouts().iter().all(|l| l.validate().is_ok()));
}

#[test]
fn sheet_and_material_layouts() {
    let mut items = roof();
    items.push(panel(5));
    let sheets = build(&items, &sheet_layout()).table;
    // Only the panel; board area 1.25 m * 2.5 m = 3.125 m2; thickness shown as height.
    assert_eq!(sheets.rows.len(), 1);
    assert!(close(num(&at(&sheets, 0, "board_area")), 3.125));
    assert!(close(num(&at(&sheets, 0, "height")), 22.0));
    assert!(close(num(&at(&sheets, 0, "width")), 1250.0));
    let summary = build(&items, &material_layout()).table;
    // C24 first: 3 pieces... volumes 0.0576 + 0.096 = 0.1536 m3 of 0.1536 + 0.006 + 0.06875 = 0.22835.
    assert_eq!(summary.rows.len(), 3);
    assert!(close(num(&at(&summary, 0, "volume")), 0.1536));
    assert!(close(
        num(&at(&summary, 0, "share:volume")),
        0.1536 / 0.22835 * 100.0
    ));
    // Running metres of the C24 rows: 3 + 3 + 4 = 10 m; the panel has none.
    assert!(close(num(&at(&summary, 0, "running_metres")), 10.0));
    assert_eq!(at(&summary, 2, "running_metres"), Cell::Empty);
}

fn piece(length: f64, count: u32) -> CutPiece {
    CutPiece {
        ripped: None,
        label: "x".into(),
        length,
        count,
    }
}

fn settings(stock: &[(f64, Option<u32>)], kerf: f64, trim: f64) -> CuttingSettings {
    CuttingSettings {
        yields: false,
        stock: stock
            .iter()
            .map(|(length, available)| StockLength {
                length: *length,
                available: *available,
            })
            .collect(),
        kerf,
        trim_start: trim,
        trim_end: trim,
    }
}

#[test]
fn cutting_plans_solved_on_paper() {
    // 1. 3000 x 2 and 2000 x 3 on 6000: two full bars, no waste.
    let plan = plan_bars(
        &[piece(3000.0, 2), piece(2000.0, 3)],
        &settings(&[(6000.0, None)], 0.0, 0.0),
    )
    .unwrap();
    assert_eq!(plan.bars.len(), 2);
    assert!(plan.waste_percent().abs() < 1e-9 && plan.optimal);
    // 2. Kerf 4, trims 8 + 8 on 1000 (usable 984): four 240 pieces need 960 + 3 * 4 = 972, a
    // fifth does not fit. Offcuts 984 - 972 = 12 and 984 - 240 = 744. Waste (2000 - 1200) / 2000.
    let plan = plan_bars(&[piece(240.0, 5)], &settings(&[(1000.0, None)], 4.0, 8.0)).unwrap();
    assert_eq!(plan.bars.len(), 2);
    assert_eq!(plan.bars[0].pieces.len(), 4);
    assert!(close(plan.bars[0].offcut, 12.0) && close(plan.bars[1].offcut, 744.0));
    assert!(close(plan.waste_percent(), 40.0));
    assert_eq!(plan.lower_bound_bars, 2);
    // 3. Best fit decreasing needs 3 bars for 500 400 300 300 300 200 on 1000, the exact search
    // finds the two bars {500, 300, 200} and {400, 300, 300}.
    let pieces = [
        piece(500.0, 1),
        piece(400.0, 1),
        piece(300.0, 3),
        piece(200.0, 1),
    ];
    let plan = plan_bars(&pieces, &settings(&[(1000.0, None)], 0.0, 0.0)).unwrap();
    assert_eq!((plan.bars.len(), plan.optimal), (2, true));
    // 4. Two stock lengths: 550 + 450 go on one 1000 bar, not on 600 + 600.
    let plan = plan_bars(
        &[piece(550.0, 1), piece(450.0, 1)],
        &settings(&[(600.0, None), (1000.0, None)], 0.0, 0.0),
    )
    .unwrap();
    assert_eq!(plan.stock_total(), 1000.0);
    // 5. One bar in stock, a piece that is too long: the rest is reported, nothing fails.
    let plan = plan_bars(
        &[piece(600.0, 2), piece(1200.0, 1)],
        &settings(&[(1000.0, Some(1))], 0.0, 0.0),
    )
    .unwrap();
    assert_eq!((plan.bars.len(), plan.unplaced.len()), (1, 2));
    // 6. 36 rafters of 5275 with 5 for the saw and 10 + 10 to trim. On 13000 there is room for two, 6500 of bar for each;
    // each on a 6000 is less: 36 * 6000 = 216 m and not 18 * 13000 = 234 m.
    let all = [4000.0, 6000.0, 8000.0, 13000.0].map(|length| (length, None));
    let plan = plan_bars(&[piece(5275.0, 36)], &settings(&all, 5.0, 10.0)).unwrap();
    assert_eq!((plan.bars.len(), plan.stock_total()), (36, 216_000.0));
    // 7. Only 10 of the 6000 are there, written as 4 and 6: the other 26 rafters lie in pairs on 13 of the 13000, 60 + 169 m.
    let few = [(6000.0, Some(4)), (13000.0, None), (6000.0, Some(6))];
    let plan = plan_bars(&[piece(5275.0, 36)], &settings(&few, 5.0, 10.0)).unwrap();
    assert_eq!((plan.bars.len(), plan.stock_total()), (23, 229_000.0));
    // 8. Of plans with the same length and number of bars the one with fewer different bars: 4 pieces of 900 on two bars
    // of 2000, not on 1000 + 3000.
    let mixed = [(1000.0, None), (2000.0, None), (3000.0, None)];
    let plan = plan_bars(&[piece(900.0, 4)], &settings(&mixed, 0.0, 0.0)).unwrap();
    assert!(plan.bars.iter().all(|bar| bar.stock_length == 2000.0) && plan.bars.len() == 2);
    // 9. Bad settings are errors.
    assert!(plan_bars(&[piece(1.0, 1)], &settings(&[], 0.0, 0.0)).is_err());
    assert!(plan_bars(&[piece(1.0, 1)], &settings(&[(1000.0, None)], -1.0, 0.0)).is_err());
}

/// The least length of bars, and the fewest bars of that length, by trying all subsets: an independent check of the search.
fn least_bars(lengths: &[f64], stock: &[f64], trim: f64, kerf: f64) -> (u64, u32) {
    let n = lengths.len();
    let shortest: Vec<Option<u64>> = (0..1usize << n)
        .map(|mask| {
            let used: f64 = (0..n)
                .filter(|i| mask >> i & 1 == 1)
                .map(|i| lengths[i] + kerf)
                .sum();
            let holds = stock
                .iter()
                .filter(|own| used <= *own - 2.0 * trim + kerf + 1e-9);
            holds.map(|own| *own as u64).min()
        })
        .collect();
    let mut best = vec![(0, 0); 1 << n];
    for mask in 1..1usize << n {
        best[mask] = (u64::MAX, 0);
        let low = mask.isolate_lowest_one();
        let mut sub = mask;
        while sub > 0 {
            let (rest, bars) = best[mask ^ sub];
            if sub & low != 0
                && let Some(own) = shortest[sub]
            {
                best[mask] = best[mask].min((rest + own, bars + 1));
            }
            sub = (sub - 1) & mask;
        }
    }
    best[(1 << n) - 1]
}

fn numbers(mut seed: u64) -> impl FnMut(u64) -> u64 {
    move |below| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    }
}

/// Every bar holds its pieces with a saw cut between them, and no piece is lost.
fn assert_sawn(plan: &BarPlan, lengths: &[f64], trim: f64, kerf: f64) {
    let mut placed: Vec<f64> = Vec::new();
    for bar in &plan.bars {
        let used: f64 = bar.pieces.iter().map(|p| p.length + kerf).sum();
        assert!(used <= bar.stock_length - 2.0 * trim + kerf + 1e-9);
        placed.extend(bar.pieces.iter().map(|p| p.length));
    }
    placed.sort_by(f64::total_cmp);
    let mut expected = lengths.to_vec();
    expected.sort_by(f64::total_cmp);
    assert_eq!(placed, expected);
}

#[test]
fn cutting_matches_exhaustive_search_and_respects_the_bound() {
    let mut next = numbers(12345);
    for _ in 0..40 {
        let n = 3 + next(6) as usize;
        let lengths: Vec<f64> = (0..n).map(|_| 200.0 + 10.0 * next(60) as f64).collect();
        let kerf = [0.0, 3.0, 5.0][next(3) as usize];
        let trim = [0.0, 10.0][next(2) as usize];
        let stock = [1500.0, 900.0, 1100.0];
        let stock = &stock[..1 + next(3) as usize];
        let pieces: Vec<CutPiece> = lengths.iter().map(|l| piece(*l, 1)).collect();
        let all: Vec<(f64, Option<u32>)> = stock.iter().map(|own| (*own, None)).collect();
        let plan = plan_bars(&pieces, &settings(&all, kerf, trim)).unwrap();
        assert_eq!(
            (plan.stock_total() as u64, plan.bars.len() as u32),
            least_bars(&lengths, stock, trim, kerf),
            "{lengths:?} on {stock:?} kerf {kerf} trim {trim}"
        );
        assert!(plan.optimal && plan.bars.len() as u32 >= plan.lower_bound_bars);
        assert_sawn(&plan, &lengths, trim, kerf);
    }
}

/// Sixty different pieces are too many for the exact search. Still nobody who offers a further length gets a worse
/// plan, but for the half percent that fewer bars may cost.
#[test]
fn a_further_stock_length_never_costs_more() {
    let mut next = numbers(7);
    let lengths: Vec<f64> = (0..60).map(|_| 700.0 + next(5000) as f64).collect();
    let pieces: Vec<CutPiece> = lengths.iter().map(|l| piece(*l, 1)).collect();
    let stock = [(6000.0, None), (13000.0, None), (8000.0, Some(5))];
    let plans = [1usize, 2, 3, 6, 7].map(|mask| {
        let own = stock.iter().enumerate();
        let own = own.filter(|(at, _)| mask >> at & 1 == 1);
        let own: Vec<_> = own.map(|(_, own)| *own).collect();
        let plan = plan_bars(&pieces, &settings(&own, 5.0, 10.0)).unwrap();
        assert_sawn(&plan, &lengths, 10.0, 5.0);
        assert!(!plan.optimal || own.len() == 1);
        let short = plan.bars.iter().filter(|bar| bar.stock_length == 8000.0);
        assert!(short.count() <= 5);
        (mask, plan.stock_total())
    });
    for (mask, length) in plans {
        for (more, other) in plans.iter().filter(|(more, _)| more & mask == mask) {
            assert!(*other <= length * 1.005, "{more} against {mask}");
        }
    }
}

/// The steps are counted for all sections together. A list with numbered bars that is solved exactly by itself is not among
/// twenty of its kind, or the program would stand still for half a minute; and what is found is the same every time.
#[test]
fn all_sections_of_a_plan_share_one_limit() {
    let mut next = numbers(3);
    let groups: Vec<CutGroup> = (0..20)
        .map(|section| CutGroup {
            material: "C24".into(),
            section: section.to_string(),
            is_steel: false,
            is_board: false,
            pieces: (0..11)
                .map(|_| piece(500.0 + next(2400) as f64, 1))
                .collect(),
        })
        .collect();
    let stock = [
        3000.0, 4000.0, 5000.0, 6000.0, 7000.0, 8000.0, 10_000.0, 13_000.0,
    ];
    let settings = settings(&stock.map(|length| (length, Some(1))), 5.0, 0.0);
    let alone = plan_cutting(&groups[..1], &settings).unwrap();
    assert!(alone.groups[0].plan.optimal);
    let all = plan_cutting(&groups, &settings).unwrap();
    assert!(all.groups.iter().any(|group| !group.plan.optimal));
    assert_eq!(all, plan_cutting(&groups, &settings).unwrap());
}

#[test]
fn a_timber_is_bought_and_sawn_as_one_size_lying_or_standing() {
    let items = [
        bar_part(1, "Riegel", "C24", 60.0, 120.0, 6000.0),
        bar_part(2, "Riegel", "C24", 120.0, 60.0, 6000.0),
    ];
    // 6000 + 5 + 6000 = 12005 of the 13000 - 10 - 10 = 12980 that a bar has: 975 are left.
    let groups = cut_groups(&items, &OversizeRules::default(), &Materials::default()).unwrap();
    let plan = plan_cutting(&groups, &settings(&[(13000.0, None)], 5.0, 10.0)).unwrap();
    let [group] = plan.groups.as_slice() else {
        panic!("{groups:?}");
    };
    assert_eq!(
        (group.section.as_str(), group.plan.bars.len()),
        ("60 x 120", 1)
    );
    assert!(close(group.plan.bars[0].offcut, 975.0));
    // One size in the order, two parts in the production list as they are drawn.
    let rows = |layout: &ListLayout, keys: [&str; 3]| -> Vec<[f64; 3]> {
        let table = build(&items, layout).table;
        let data = (0..table.rows.len()).filter(|row| table.rows[*row].kind == RowKind::Data);
        data.map(|row| keys.map(|key| num(&at(&table, row, key))))
            .collect()
    };
    let ordered = rows(&order_layout(), ["order_width", "order_height", "count"]);
    assert_eq!(ordered, [[60.0, 120.0, 2.0]]);
    let mut drawn = rows(&production_layout(), ["width", "height", "count"]);
    drawn.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(drawn, [[60.0, 120.0, 1.0], [120.0, 60.0, 1.0]]);
}

/// What is written is never shorter than the timber: 4000.04 is 4000.1 to buy and to saw. A thousandth is the
/// rounding of the solid and no wood.
#[test]
fn a_written_length_is_not_shorter_than_the_timber() {
    let parts = (1..).zip([4000.0, 4000.0004, 4000.04]);
    let items: Vec<ListItem> = parts
        .map(|(id, length)| bar_part(id, "Riegel", "C24", 60.0, 120.0, length))
        .collect();
    let numbers: Vec<PartInput> = items.iter().map(|item| item.part.clone()).collect();
    let numbers = number(&numbers, &NumberingSettings::default()).unwrap();
    // How many there are of each length as it is written.
    let read = |layout: &ListLayout, key: &str, numbering: Option<&Numbering>| {
        let context = ListContext {
            numbering,
            materials: &Materials::default(),
            oversize: &OversizeRules::default(),
            missing_volume: MissingVolume::Gross,
            numbers: &BTreeSet::new(),
            language: Language::German,
        };
        let table = build_list(&items, layout, &context).unwrap().table;
        let rows = (0..table.rows.len()).filter(|row| table.rows[*row].kind == RowKind::Data);
        let rows = rows.map(|row| {
            let length = num(&at(&table, row, key));
            (format!("{length:.1}"), num(&at(&table, row, "count")))
        });
        let mut rows: Vec<(String, f64)> = rows.collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows
    };
    let apart = [("4000.0".to_owned(), 2.0), ("4000.1".to_owned(), 1.0)];
    assert_eq!(read(&order_layout(), "order_length", None), apart);
    assert_eq!(read(&production_layout(), "length", None), apart);
    // Equal but for the tolerance they have one number, and one row that is long enough for all.
    let one = [("4000.1".to_owned(), 3.0)];
    assert_eq!(read(&production_layout(), "length", Some(&numbers)), one);

    let groups = cut_groups(&items, &OversizeRules::default(), &Materials::default()).unwrap();
    let plan = plan_cutting(&groups, &settings(&[(13000.0, None)], 5.0, 10.0)).unwrap();
    let table = cutting_table(&plan, Language::English);
    let pieces = Cell::Text("1 × 4000.1; 2 × 4000.0".to_owned());
    assert_eq!(at(&table, 0, "pieces"), pieces);
}

#[test]
fn cutting_from_the_list_uses_order_lengths() {
    let mut items = roof();
    items.push(panel(5));
    let groups = cut_groups(&items, &rules(), &Materials::default()).unwrap();
    // C24 60 x 160 (order length 3250, two pieces), C24 120 x 200 (4250), larch 40 x 60 (2500);
    // the panel is no bar.
    let summary: Vec<(String, String, f64, u32)> = groups
        .iter()
        .flat_map(|g| {
            g.pieces
                .iter()
                .map(|p| (g.material.clone(), g.section.clone(), p.length, p.count))
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("C24".to_owned(), "120 x 200".to_owned(), 4250.0, 1),
            ("C24".to_owned(), "60 x 160".to_owned(), 3250.0, 2),
            ("Lärche".to_owned(), "40 x 60".to_owned(), 2500.0, 1),
        ]
    );
    // On 6000: two 3250 do not fit one bar (6500), so the rafters need two bars, 12000 mm of
    // stock for 6500 mm of pieces: waste 5500 / 12000 = 45.83 percent.
    let plan = plan_cutting(&groups, &settings(&[(6000.0, None)], 0.0, 0.0)).unwrap();
    let rafters = &plan.groups[1].plan;
    assert_eq!(rafters.bars.len(), 2);
    assert!(close(rafters.waste_percent(), 5500.0 / 12000.0 * 100.0));
    let table = cutting_table(&plan, Language::German);
    // Equal bars are one row, with one decimal as in the other lists: 2 bars of "1 × 3250,0".
    let row = table
        .rows
        .iter()
        .find(|r| r.cells[1] == Cell::Text("60 x 160".into()))
        .unwrap();
    assert_eq!(row.cells[2], Cell::Integer(2));
    assert_eq!(row.cells[4], Cell::Text("1 × 3250,0".into()));
    assert_eq!(table.totals[2], Cell::Integer(4));

    // Three pieces of 7000 and one of 6500 are too long for 6000: a line for each length. A side of 149.13 stands
    // there as in the order list, never less than the timber.
    let long = |id, length| bar_part(id, "Lang", "Eiche", 20.0, 149.13, length);
    let items = [
        long(1, 7000.0),
        long(2, 6500.0),
        long(3, 7000.0),
        long(4, 7000.0),
    ];
    let groups = cut_groups(&items, &OversizeRules::default(), &Materials::default()).unwrap();
    let plan = plan_cutting(&groups, &settings(&[(6000.0, None)], 0.0, 0.0)).unwrap();
    let table = cutting_table(&plan, Language::German);
    let lines: Vec<_> = table
        .rows
        .iter()
        .map(|row| (&row.cells[1], &row.cells[4]))
        .collect();
    let text = |text: &str| Cell::Text(text.into());
    let side = text("20 x 149,2");
    assert_eq!(
        lines,
        [(&side, &text("3 × 7000,0")), (&side, &text("1 × 6500,0"))]
    );

    // The sides of a section have the decimal sign of the language, too.
    let batten = [bar_part(1, "Keilbrett", "C24", 26.24, 55.0, 1000.0)];
    let groups = cut_groups(&batten, &OversizeRules::default(), &Materials::default()).unwrap();
    let plan = plan_cutting(&groups, &settings(&[(6000.0, None)], 0.0, 0.0)).unwrap();
    for (language, section) in [
        (Language::German, "26,3 x 55"),
        (Language::English, "26.3 x 55"),
    ] {
        let table = cutting_table(&plan, language);
        assert_eq!(table.rows[0].cells[1], Cell::Text(section.into()));
    }
}

fn read_xlsx(bytes: &[u8]) -> Xlsx<Cursor<Vec<u8>>> {
    open_workbook_from_rs(Cursor::new(bytes.to_vec())).unwrap()
}

#[test]
fn xlsx_has_real_numbers_formulas_and_text_stays_text() {
    let mut items = roof();
    // Names that a spreadsheet would take for formulas.
    items[0].part.name = "=1+1".into();
    items[1].part.name = "@SUM(A1)".into();
    items[2].part.name = "+cmd".into();
    items[3].part.name = "-2".into();
    let layout = ListLayout {
        group_by: vec![ColumnField::Material],
        ..production_layout()
    };
    let mut t = build(&items, &layout).table;
    t.notes.push(Message::new("=note", "=Hinweis"));
    let bytes = to_xlsx(&t, Language::German).unwrap();
    let mut book = read_xlsx(&bytes);
    assert_eq!(book.sheet_names(), ["Produktionsliste"]);
    let range = book.worksheet_range("Produktionsliste").unwrap();
    let text = |row: u32, col: u32| match range.get_value((row, col)) {
        Some(Data::String(s)) => s.clone(),
        other => panic!("({row},{col}): {other:?}"),
    };
    let float = |row: u32, col: u32| match range.get_value((row, col)) {
        Some(Data::Float(x)) => *x,
        Some(Data::Int(x)) => *x as f64,
        other => panic!("({row},{col}): {other:?}"),
    };
    assert_eq!(text(0, 0), "Nr.");
    assert_eq!(text(0, 5), "Breite [mm]");
    // Layout: number, count, name, group, material, width, height, length, volume each, volume,
    // weight each, weight, comment. Four different parts sorted by material (C24 ... Lärche):
    // rows 1 to 3 are C24 (+ one subtotal), then larch.
    let names: Vec<String> = (1..=6)
        .filter(|r| matches!(range.get_value((*r, 2)), Some(Data::String(_))))
        .map(|r| text(r, 2))
        .collect();
    for hostile in ["=1+1", "@SUM(A1)", "+cmd", "-2"] {
        assert!(names.iter().any(|n| n == hostile), "{hostile} in {names:?}");
    }
    // The subtotal of C24 is a formula over the three rows above it, with its value stored.
    // The column of the volume is J (index 9): Sparren pair, 0.0576, and purlin 0.096.
    let formulas = book.worksheet_formula("Produktionsliste").unwrap();
    let volume_formula = formulas.get_value((4, 9)).unwrap();
    assert_eq!(volume_formula, "SUBTOTAL(9,J2:J4)");
    assert!(close(float(4, 9), 0.0576 + 0.096));
    // Grand total below the larch subtotal: row index 7 (header, 3 + 1 + 1 + 1 rows).
    let grand = formulas.get_value((7, 9)).unwrap();
    assert_eq!(grand, "SUBTOTAL(9,J2:J7)");
    assert!(close(float(7, 9), 0.0576 + 0.096 + 0.006));
    // The note has a line free above it.
    assert_eq!(text(9, 0), "=Hinweis");
    // Number cells are numbers with the width of the heading; the header is frozen.
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut sheet = String::new();
    zip.by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet)
        .unwrap();
    assert!(sheet.contains(r#"state="frozen""#) && sheet.contains(r#"ySplit="1""#));
    assert!(sheet.contains("<cols>") && sheet.contains("customWidth"));
    assert!(!sheet.contains("<f>1+1"), "text must not become a formula");
    let names: Vec<String> = zip.file_names().flatten().map(|n| n.into_owned()).collect();
    assert!(
        names
            .iter()
            .all(|n| !n.contains("vba") && !n.contains("externalLink"))
    );
    // Two lines of a project and a free one push everything down by three.
    t.head = vec![Message::new("=2+2", "=2+2"), Message::new("No. 5", "No. 5")];
    let bytes = to_xlsx(&t, Language::German).unwrap();
    let mut book = read_xlsx(&bytes);
    let range = book.worksheet_range("Produktionsliste").unwrap();
    for (row, text) in [(0, "=2+2"), (1, "No. 5"), (3, "Nr.")] {
        assert_eq!(range.get_value((row, 0)), Some(&Data::String(text.into())));
    }
    let formulas = book.worksheet_formula("Produktionsliste").unwrap();
    assert_eq!(formulas.get_value((7, 9)).unwrap(), "SUBTOTAL(9,J5:J7)");
    assert_eq!(formulas.get_value((10, 9)).unwrap(), "SUBTOTAL(9,J5:J10)");
}

/// Names that Excel refuses would cost the whole file: twice the same, too long, with signs it does not take, its own.
#[test]
fn every_table_of_a_book_has_a_sheet_of_its_own() {
    let mut other = build(&roof(), &production_layout()).table;
    other.rows.truncate(1);
    let table = build(&roof(), &production_layout()).table;
    let long = "a".repeat(40);
    let names = ["EG", "eg", "1/2: *", &long, &long, "History", ""];
    let tables: Vec<(String, &ListTable)> = (names.iter().enumerate())
        .map(|(at, name)| ((*name).to_owned(), if at == 1 { &other } else { &table }))
        .collect();
    let bytes = to_xlsx_book("Listen", &tables, Language::German).unwrap();
    let mut book = read_xlsx(&bytes);
    let cut = |letters: usize, tail: &str| format!("{}{tail}", "a".repeat(letters));
    let expected = [
        "EG".to_owned(),
        "eg (2)".to_owned(),
        "12".to_owned(),
        cut(31, ""),
        cut(27, " (2)"),
        "History (2)".to_owned(),
        "List".to_owned(),
    ];
    assert_eq!(book.sheet_names(), expected);
    let rows =
        |book: &mut Xlsx<Cursor<Vec<u8>>>, name: &str| book.worksheet_range(name).unwrap().height();
    let (first, second) = (rows(&mut book, "EG"), rows(&mut book, "eg (2)"));
    assert_eq!(first - second, table.rows.len() - 1);
}

#[test]
fn csv_of_a_list_has_headings_in_the_chosen_language_and_all_rows() {
    let t = build(&roof(), &order_layout()).table;
    let text = String::from_utf8(list_to_csv(&t, &CsvSettings::international()).unwrap()).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines[0],
        "Material,Order width [mm],Order height [mm],Order length [mm],Qty,Order running metres [m],Order volume [m3]"
    );
    // Header, 5 data and subtotal rows, one totals row.
    assert_eq!(lines.len(), 7);
    assert!(lines[3].starts_with("Σ C24,"));
    assert!(lines[6].starts_with("Σ,"));
}

fn priced(name: &str, amount: f64, unit: frato_materials::Unit) -> frato_materials::Material {
    frato_materials::Material {
        price: Some(frato_materials::Price { amount, unit }),
        ..frato_materials::Material::bare(name, 420.0)
    }
}

fn build_priced(
    items: &[ListItem],
    layout: &ListLayout,
    rows: &[frato_materials::Material],
) -> BuiltList {
    let numbers: Vec<PartInput> = items.iter().map(|i| i.part.clone()).collect();
    let numbering = number(&numbers, &NumberingSettings::default()).unwrap();
    let materials = Materials::new(rows, &[]);
    let oversize = rules();
    build_list(
        items,
        layout,
        &ListContext {
            numbering: Some(&numbering),
            materials: &materials,
            oversize: &oversize,
            missing_volume: MissingVolume::Gross,
            numbers: &BTreeSet::new(),
            language: Language::German,
        },
    )
    .unwrap()
}

#[test]
fn sheets_are_priced_by_the_ordered_rectangle() {
    let mut sheet = bar_part(1, "Panel", "OSB", 500.0, 18.0, 2000.0);
    sheet.part.section = Section::Panel {
        width: 500.0,
        thickness: 18.0,
    };
    let prices = [priced("OSB", 10.0, frato_materials::Unit::SquareMetre)];
    let rules = OversizeRules::new(vec![OversizeRule {
        length: Direction::new(100.0, 0.0),
        width: Direction::new(20.0, 0.0),
        height: Direction::new(2.0, 0.0),
        ..OversizeRule::default()
    }]);
    let ctx = ListContext {
        numbering: None,
        materials: &Materials::new(&prices, &[]),
        oversize: &rules,
        missing_volume: MissingVolume::Gross,
        numbers: &BTreeSet::new(),
        language: Language::English,
    };
    // 2.1 x 0.52 at 10/m2 to buy, 2 x 0.5 on the wall.
    let mut order = order_layout();
    order.columns.push(ColumnSpec::new(ColumnField::BoardArea));
    let mut net = sheet_layout();
    net.columns.push(ColumnSpec::new(ColumnField::Price));
    for (layout, key, area, price) in [
        (order, "order_price", 1.092, 10.92),
        (net, "price", 1.0, 10.0),
    ] {
        let table = build_list(std::slice::from_ref(&sheet), &layout, &ctx)
            .unwrap()
            .table;
        for (field, expected) in [("board_area", area), (key, price)] {
            assert!(close(num(&at(&table, 0, field)), expected));
            assert!(close(num(&table.totals[column(&table, field)]), expected));
        }
    }
}

#[test]
fn prices_follow_the_unit_of_the_price_and_a_sum_says_what_it_leaves_out() {
    use frato_materials::Unit;
    // Hand-derived. 120 x 240 x 1000 mm is 0.0288 m3: at 450 per m3 that is 12.96. A 40 x 60 x 3000 batten
    // is 3 m: at 5 per m that is 15. Four screws at 2 per piece are 8. Ordered in the sizes of the
    // rule for C24 (+50 and a step of 250 in length: 1000 -> 1250), 0.12 * 0.24 * 1.25 = 0.036 m3: 16.20.
    let mut screws = bar_part(3, "Schraube", "Schraube", 5.0, 5.0, 50.0);
    screws.quantity = 4;
    let items = vec![
        bar_part(1, "Pfosten", "C24", 120.0, 240.0, 1000.0),
        bar_part(2, "Latte", "Latte", 40.0, 60.0, 3000.0),
        screws,
    ];
    let rows = [
        priced("C24", 450.0, Unit::CubicMetre),
        priced("Latte", 5.0, Unit::Metre),
        priced("Schraube", 2.0, Unit::Piece),
    ];
    let production = production_layout();
    let built = build_priced(&items, &production, &rows);
    let t = &built.table;
    let price_of = |name: &str| {
        let row = (0..t.rows.len())
            .find(|r| at(t, *r, "name") == Cell::Text(name.into()))
            .unwrap();
        num(&at(t, row, "price"))
    };
    assert!(close(price_of("Pfosten"), 12.96));
    assert!(close(price_of("Latte"), 15.0));
    assert!(close(price_of("Schraube"), 8.0));
    assert!(close(num(&t.totals[column(t, "price")]), 35.96));
    assert!(
        t.columns.iter().all(|c| c.key != "unpriced"),
        "nothing is missing, so nothing is counted"
    );
    let order = build_priced(&items[..1], &order_layout(), &rows);
    let o = &order.table;
    assert!(close(num(&o.totals[column(o, "order_price")]), 16.2));

    // Two boards of 160, 5 m long, one of them ripped to 100: 0.8 + 0.5 = 1.3 m2 are on the wall, and 1.6 m2 are bought.
    let boards = [(6, 160.0), (7, 100.0)].map(|(id, width)| {
        let mut board = bar_part(id, "Brett", "Schalung", width, 24.0, 5000.0);
        board.part.section = Section::Panel {
            thickness: 24.0,
            width,
        };
        board.board = Some(160.0);
        board
    });
    let planks = [priced("Schalung", 20.0, Unit::SquareMetre)];
    // A list of one's own with both columns says the same.
    let mut own = order_layout();
    own.id = "own".into();
    own.columns.push(ColumnSpec::new(ColumnField::BoardArea));
    for layout in [order_layout(), own] {
        let order = build_priced(&boards, &layout, &planks).table;
        let sums = ["board_area", "order_price"].map(|key| num(&order.totals[column(&order, key)]));
        assert!(close(sums[0], 1.6) && close(sums[1], 32.0), "{sums:?}");
    }
    let net = build_priced(&boards, &production, &planks).table;
    assert!(close(num(&net.totals[column(&net, "price")]), 26.0));

    // One part without a price: the sum stays, and the count of what it leaves out stands beside it.
    let mut more = items.clone();
    more.push(bar_part(4, "Eibe", "Eibe", 100.0, 100.0, 1000.0));
    more.push(bar_part(5, "Eibe 2", "Eibe", 100.0, 100.0, 2000.0));
    let built = build_priced(&more, &production, &rows);
    let t = &built.table;
    assert!(close(num(&t.totals[column(t, "price")]), 35.96));
    assert!(close(num(&t.totals[column(t, "unpriced")]), 2.0));

    // Two posts under one name, only the C24 priced: 0.0288 * 450 = 12.96
    // for that one, not 6.48 apiece. Even a formula alone must say what is missing.
    let pair = [
        items[0].clone(),
        bar_part(4, "Pfosten", "GL24h", 120.0, 240.0, 1000.0),
    ];
    for fields in [
        "name;count;price;=price/count",
        "name;count;=order_price/count",
    ] {
        let quote = ListLayout {
            columns: fields
                .split(';')
                .map(|key| ColumnSpec::new(ColumnField::from_key(key)))
                .collect(),
            merge_equal: true,
            grand_total: true,
            ..ListLayout::default()
        };
        let t = build_priced(&pair, &quote, &rows).table;
        assert_eq!(t.rows.len(), 2);
        assert!(close(num(&t.totals[column(&t, "unpriced")]), 1.0));
        let each = fields.split(';').count() - 1;
        let known: Vec<_> = t
            .rows
            .iter()
            .filter_map(|row| match row.cells[each] {
                Cell::Number { value, .. } => Some(value),
                _ => None,
            })
            .collect();
        assert_eq!(known.len(), 1);
        assert!(close(
            known[0],
            if fields.contains("order_price") {
                16.20
            } else {
                12.96
            }
        ));
    }

    // 1 m at 1.004 is written 1.00 on each of three lines, so the sum is 3.00 and not 3.01.
    let lines: Vec<_> = (1..=3)
        .map(|id| bar_part(id, &format!("L{id}"), "Latte", 40.0, 60.0, 1000.0))
        .collect();
    let t = build_priced(&lines, &production, &[priced("Latte", 1.004, Unit::Metre)]).table;
    assert!(close(num(&t.totals[column(&t, "price")]), 3.0));

    // No price anywhere: no price column and no count.
    let none = build_priced(&items, &production, &[]);
    assert!(none.table.columns.iter().all(|c| !c.key.contains("price")));
}

/// The group is in no column. Studs at 10 a metre, of 1 m in A, 2 m in B and 1 m in no group, cost 10, 20 and 10.
#[test]
fn a_group_that_the_list_does_not_show_keeps_its_own_sum() {
    let stud = |id, group: &str, length| {
        let mut item = bar_part(id, "Ständer", "Latte", 40.0, 60.0, length);
        item.part.group = group.into();
        item
    };
    let items = [
        stud(1, "", 1000.0),
        stud(2, "B", 2000.0),
        stud(3, "A", 1000.0),
    ];
    let layout = ListLayout {
        columns: vec![
            ColumnSpec::new(ColumnField::Name),
            ColumnSpec::new(ColumnField::Price),
        ],
        group_by: vec![ColumnField::Group],
        merge_equal: true,
        grand_total: true,
        ..ListLayout::default()
    };
    let rows = [priced("Latte", 10.0, frato_materials::Unit::Metre)];
    let table = build_priced(&items, &layout, &rows).table;
    let shown = table.rows.iter().map(|row| match &row.cells[0] {
        Cell::Text(text) => (text.as_str(), num(&row.cells[1])),
        other => panic!("{other:?}"),
    });
    let expected = [
        ("Ständer", 10.0),
        ("Σ A", 10.0),
        ("Ständer", 20.0),
        ("Σ B", 20.0),
        ("Ständer", 10.0),
        ("Σ ohne Gruppe", 10.0),
    ];
    assert_eq!(shown.collect::<Vec<_>>(), expected);
    assert_eq!(num(&table.totals[1]), 40.0);
}

/// An own field of numbers is one in the spreadsheet too, with the decimals that were typed; what is no number in
/// it stays text.
#[test]
fn a_field_of_numbers_is_written_as_numbers() {
    let typed = ["offen", "10", "2,5", "", "2.15", "1e3", "1.250"];
    let items: Vec<ListItem> = (1u64..)
        .zip(typed)
        .map(|(id, text)| {
            let mut item = bar_part(id, &format!("S{id}"), "C24", 60.0, 60.0, 1000.0);
            item.attributes.insert("Los".into(), text.into());
            item
        })
        .collect();
    let layout = ListLayout {
        columns: vec![
            ColumnSpec::new(ColumnField::Name),
            ColumnSpec::new(ColumnField::Attribute("Los".into())),
            ColumnSpec::new(ColumnField::Length),
            ColumnSpec::new(ColumnField::Length).unit(Unit::M),
        ],
        sort: vec![SortKey::up(ColumnField::Attribute("Los".into()))],
        name_de: "L".into(),
        ..ListLayout::default()
    };
    let materials = Materials::default();
    let context = ListContext {
        numbering: None,
        materials: &materials,
        oversize: &OversizeRules::default(),
        missing_volume: MissingVolume::Gross,
        numbers: &BTreeSet::from(["Los".to_owned()]),
        language: Language::German,
    };
    let table = build_list(&items, &layout, &context).unwrap().table;
    let number = |value, decimals| Cell::Number { value, decimals };
    let cells: Vec<Cell> = table.rows.iter().map(|row| row.cells[1].clone()).collect();
    let expected = [
        number(1.25, 3),
        number(2.15, 2),
        number(2.5, 1),
        number(10.0, 0),
        Cell::Text("1e3".into()),
        Cell::Text("offen".into()),
        Cell::Empty,
    ];
    assert_eq!(cells, expected);
    // Two columns of one field are two columns.
    let keys: Vec<&str> = table.columns.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["name", "attr:Los", "length", "length#2"]);
    assert_eq!(num(&at(&table, 0, "length#2")), 1.0);
    let bytes = to_xlsx(&table, Language::German).unwrap();
    let range = read_xlsx(&bytes).worksheet_range("L").unwrap();
    assert_eq!(range.get_value((1, 1)), Some(&Data::Float(1.25)));
    // Each keeps its decimals in Excel too: one, none and three.
    let mut book = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut styles = String::new();
    let mut file = book.by_name("xl/styles.xml").unwrap();
    std::io::Read::read_to_string(&mut file, &mut styles).unwrap();
    for format in ["\"0.0\"", "\"0.000\""] {
        assert!(styles.contains(format), "{format} in {styles}");
    }
}

/// Columns that are worked out. The roof has two rafters 60 x 160 x 3000, a purlin 120 x 200 x 4000 and a batten
/// 40 x 60 x 2500, here with one more rafter of 3500. The length is in no column: that one has a row of its own where the
/// formula has the length, and one with the others where it has not.
#[test]
fn a_formula_is_worked_out_for_each_row_and_summed_where_that_makes_sense() {
    let mut items = roof();
    items.push(bar_part(5, "Sparren", "C24", 60.0, 160.0, 3500.0));
    for (item, hours) in items.iter_mut().zip(["0,5", "0,5", "viel"]) {
        item.attributes.insert("Std".into(), hours.into());
    }
    let nothing = None;
    // The formula, how it is kept, the rows (rafters, purlin, batten, and the longer rafter if apart) and the sum.
    for (formula, kept, rows, sum) in [
        (
            "=count * length / 1000",
            "=count*length/1000",
            vec![Some(6.0), Some(4.0), Some(2.5), Some(3.5)],
            Some(16.0),
        ),
        (
            "=(width+height)*2*count/1000",
            "=(width+height)*2*count/1000",
            vec![Some(1.32), Some(0.64), Some(0.2)],
            Some(2.16),
        ),
        // 0.0912 m3 on 9.5 m, 0.096 on 4 and so on: of the row as a whole, and there is no such sum.
        (
            "=1000*volume/running_metres",
            "=1000*volume/running_metres",
            vec![Some(9.6), Some(24.0), Some(2.4)],
            nothing,
        ),
        (
            "=-length-(width-height)",
            "=-length-(width-height)",
            vec![Some(-2900.0), Some(-3920.0), Some(-2480.0), Some(-3400.0)],
            nothing,
        ),
        ("=10,5-2.5*2", "=10.5-2.5*2", vec![Some(5.5); 3], nothing),
        // No surface is known, and nothing can be divided by nothing.
        (
            "=volume/surface",
            "=volume/surface",
            vec![nothing; 3],
            nothing,
        ),
        (
            "=count/(width-width)",
            "=count/(width-width)",
            vec![nothing; 3],
            nothing,
        ),
        // An own field where it holds a number: 0.5 h for each of the two rafters.
        (
            "=[attr:Std]*count",
            "=[attr:Std]*count",
            vec![Some(1.0), nothing, nothing, nothing],
            Some(1.0),
        ),
    ] {
        let text = format!(
            r#"{{"columns": [{{"field": "name"}}, {{"field": "count"}}, {{"field": "{formula}", "decimals": 4}}],
                "merge_equal": true, "grand_total": true}}"#
        );
        let layout = ListLayout::from_json(text.as_bytes()).unwrap();
        assert_eq!(layout.columns[2].field.key(), kept);
        let t = build(&items, &layout).table;
        let value = |cell: &Cell| (*cell != Cell::Empty).then(|| num(cell));
        let is_same = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => close(a, b),
            (a, b) => a == b,
        };
        let found: Vec<_> = t.rows.iter().map(|row| value(&row.cells[2])).collect();
        let fits =
            found.len() == rows.len() && found.iter().zip(&rows).all(|(a, b)| is_same(*a, *b));
        assert!(fits, "{formula}: {found:?}");
        let total = value(&t.totals[2]);
        assert!(is_same(total, sum), "{formula}: {total:?}");
    }
    // Money is added up as it is read: 1 / 3 is 0.33 on each of three lines.
    let lines: Vec<_> = (1..=3)
        .map(|id| bar_part(id, &format!("L{id}"), "Latte", 40.0, 60.0, 1000.0))
        .collect();
    let third = ColumnSpec::new(ColumnField::from_key("=price/3"));
    let layout = ListLayout {
        columns: vec![ColumnSpec::new(ColumnField::Name), third],
        grand_total: true,
        ..ListLayout::default()
    };
    let latte = priced("Latte", 1.0, frato_materials::Unit::Metre);
    let t = build_priced(&lines, &layout, &[latte]).table;
    assert!(close(num(&t.totals[1]), 0.99));
    assert_eq!(t.columns[1].label.de, "Preis / 3");
}

/// What is no formula stays text that shows nothing, as a field of a newer version, however deep a hostile file goes.
#[test]
fn what_is_no_formula_is_kept_and_shows_nothing() {
    let deep = format!("={}", "(".repeat(1 << 20));
    let shares = format!("={}", "length+share:=".repeat(14));
    for text in [
        "=",
        "=length+",
        "=(length",
        "=length)",
        "=length width",
        "=name*2",
        "=share:count",
        "==length",
        "=nonsense*2",
        "=1.2.3",
        "share:=count*2",
        &deep,
        &shares,
    ] {
        let field = ColumnField::from_key(text);
        let short: String = text.chars().take(30).collect();
        assert_eq!(field, ColumnField::Unknown(text.to_owned()), "{short}");
    }
    let mut layout = production_layout();
    layout.group_by = vec![ColumnField::from_key("=length*2")];
    assert!(layout.validate().is_err());
}

/// The trims of 10 at both ends give way for a piece that would need the next length only for them. By hand, with a kerf of 5:
/// - 7000 is a bar of 7000 with nothing left, 4990 one of 5000 with 10 left; 4980 has its trims.
/// - 7000 and 5900 come from one of 13000 (7000 + 5 + 5900 = 12905 of 12980) and not from two of 7000, which are 14000.
/// - Of two pieces of 5000 only one finds the single bar of 5000, the other needs 6000.
#[test]
fn trims_give_way_for_a_piece_as_long_as_a_bar() {
    let any = [5000.0, 7000.0, 8000.0].map(|length| (length, None));
    for (pieces, stock, bars, tight) in [
        (vec![(7000.0, 2)], &any[..], vec![(7000.0, 0.0); 2], 2),
        (vec![(4990.0, 1)], &any[..], vec![(5000.0, 10.0)], 1),
        (vec![(4980.0, 1)], &any[..], vec![(5000.0, 0.0)], 0),
        (
            vec![(7000.0, 1), (5900.0, 1)],
            &[(7000.0, None), (13000.0, None)],
            vec![(13000.0, 75.0)],
            0,
        ),
        (
            vec![(5000.0, 2)],
            &[(5000.0, Some(1)), (6000.0, None)],
            vec![(6000.0, 980.0), (5000.0, 0.0)],
            1,
        ),
    ] {
        let settings = CuttingSettings {
            yields: true,
            ..settings(stock, 5.0, 10.0)
        };
        let asked: Vec<CutPiece> = pieces
            .iter()
            .map(|(length, count)| piece(*length, *count))
            .collect();
        let plan = plan_bars(&asked, &settings).unwrap();
        let own: Vec<(f64, f64)> = (plan.bars.iter())
            .map(|bar| (bar.stock_length, bar.offcut.round()))
            .collect();
        assert_eq!(own, bars, "{pieces:?}");
        assert_eq!(
            plan.bars.iter().filter(|bar| bar.is_tight).count(),
            tight,
            "{pieces:?}"
        );
        assert!(plan.unplaced.is_empty());
    }
}
