#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
//! Whole boards to order. A wrong plan costs boards or leaves the site without one.

use frato_command::{Cell, Language};
use frato_lists::{
    BoardPlan, BoardSize, GroupBoards, RowKind, board_steps, board_table, plan_boards,
};

fn size(length: f64, width: f64, available: Option<u32>) -> BoardSize {
    BoardSize {
        length,
        width,
        available,
    }
}

fn plan(pieces: &[(usize, [f64; 2])], sizes: &[BoardSize], kerf: f64) -> BoardPlan {
    let all = pieces
        .iter()
        .flat_map(|(count, sides)| vec![*sides; *count]);
    let all: Vec<_> = all.collect();
    plan_boards(&all, sizes, kerf, board_steps(&[all.len()])[0]).unwrap()
}

/// Boards are written as (count, size, largest rest).
#[test]
fn boards_are_counted_with_their_rests() {
    const SMALL: [f64; 2] = [2500.0, 1250.0];
    const LARGE: [f64; 2] = [5000.0, 2500.0];
    let small = [size(2500.0, 1250.0, None)];
    let both = [size(2500.0, 1250.0, None), size(5000.0, 2500.0, None)];
    let cases = [
        // Two halves are exactly one board, but the saw takes 5: then each half needs a board, and 2500 - 1250 - 5 = 1245
        // by 1250 is left of it.
        (
            vec![(4, [1250.0, 1250.0])],
            &small[..],
            0.0,
            vec![(2, SMALL, None)],
            0,
        ),
        (
            vec![(4, [1250.0, 1250.0])],
            &small[..],
            5.0,
            vec![(4, SMALL, Some([1250.0, 1245.0]))],
            0,
        ),
        // A sheet of a wall is 1250 along it and 2500 up: it lies across the board.
        (
            vec![(3, [1250.0, 2500.0])],
            &small[..],
            5.0,
            vec![(3, SMALL, None)],
            0,
        ),
        // Two strips of 600 with a cut after each: 1250 - 2 * 605 = 40 is left. The third is alone: 1250 - 605 = 645.
        (
            vec![(3, [2500.0, 600.0])],
            &small[..],
            5.0,
            vec![
                (1, SMALL, Some([2500.0, 40.0])),
                (1, SMALL, Some([2500.0, 645.0])),
            ],
            0,
        ),
        // 0.1 mm too long is too long, and is said.
        (
            vec![(1, [2500.1, 600.0]), (1, [2500.0, 1250.0])],
            &small[..],
            5.0,
            vec![(1, SMALL, None)],
            1,
        ),
        // The two small pieces would fit on a second large board, 12.5 m2, or on two small ones, 6.25 m2. Of the large one
        // 2500 - 2405 = 95 is left along it, of a small one 2500 by 1250 - 1205 = 45, more than 95 by 1250.
        (
            vec![(1, [4900.0, 2400.0]), (2, [2400.0, 1200.0])],
            &both[..],
            5.0,
            vec![
                (1, LARGE, Some([5000.0, 95.0])),
                (2, SMALL, Some([1250.0, 95.0])),
            ],
            0,
        ),
    ];
    for (at, (pieces, sizes, kerf, boards, unplaced)) in cases.into_iter().enumerate() {
        let done = plan(&pieces, sizes, kerf);
        let mut found: Vec<(usize, [f64; 2], Option<[f64; 2]>)> = Vec::new();
        for board in &done.boards {
            match found
                .iter_mut()
                .find(|own| own.1 == board.size && own.2 == board.rest)
            {
                Some(own) => own.0 += 1,
                None => found.push((1, board.size, board.rest)),
            }
        }
        assert_eq!(found, boards, "case {at}");
        assert_eq!(done.unplaced.len(), unplaced, "case {at}");
    }
    // A board holds two of these pieces. What is in stock is used up once, also if there are more pieces than are planned
    // at a time: of six pieces two are left, of 300 on three boards 294.
    for (pieces, stock, left) in [(6, 2, 2), (300, 3, 294)] {
        let sizes = [size(2500.0, 1250.0, Some(stock))];
        let done = plan(&[(pieces, [1200.0, 1200.0])], &sizes, 5.0);
        assert_eq!(
            [done.boards.len(), done.unplaced.len()],
            [stock as usize, left]
        );
    }
}

/// A house with more pieces than are planned at once: nothing is lost, nothing is there twice, every board holds what is
/// put on it, and there is no board too many. A piece of 1200 by 800 and one of 1200 by 400 lie side by side on the width
/// of 1250: 800 + 5 + 400 = 1205. Two such pairs, 1200 + 5 + 1200 = 2405, lie along the 2500: 400 pairs fill 200 boards.
#[test]
fn many_pieces_are_all_there_once() {
    let pieces = [(400, [1200.0, 800.0]), (400, [400.0, 1200.0])];
    let done = plan(&pieces, &[size(2500.0, 1250.0, None)], 5.0);
    assert!(done.unplaced.is_empty());
    for (count, sides) in [(400, [1200.0, 800.0]), (400, [1200.0, 400.0])] {
        let all = done.boards.iter().flat_map(|board| &board.pieces);
        assert_eq!(all.filter(|piece| **piece == sides).count(), count);
    }
    assert_eq!(done.boards.len(), 200);
}

/// Sheets of a house on boards of three sizes. The packing crate had no proper order for places on boards of several sizes,
/// and the sort of the standard library stopped the program there. Every piece fits, so all of them have a place.
#[test]
fn many_pieces_on_several_sizes_do_not_stop_the_program() {
    let pieces: Vec<(usize, [f64; 2])> = (0..600)
        .map(|at| {
            let of = |step: usize, room: usize| (100 + at * step % room) as f64;
            (1, [of(377, 2700), of(211, 1100)])
        })
        .collect();
    let sizes = [[2500.0, 1250.0], [2800.0, 1250.0], [3000.0, 1250.0]];
    let sizes = sizes.map(|[length, width]| size(length, width, None));
    let done = plan(&pieces, &sizes, 5.0);
    let placed: usize = done.boards.iter().map(|board| board.pieces.len()).sum();
    assert_eq!([placed, done.unplaced.len()], [600, 0]);
}

/// 800 different pieces on boards of two sizes are laid as carefully as on one, or the second size would cost boards. Two
/// sizes made the plan a simple one before.
#[test]
fn a_further_size_never_costs_more() {
    let pieces: Vec<(usize, [f64; 2])> = (0..800)
        .map(|at| {
            (
                1,
                [
                    300.0 + f64::from(at % 40) * 30.0,
                    200.0 + f64::from(at / 40) * 40.1,
                ],
            )
        })
        .collect();
    let sizes = [size(2500.0, 1250.0, None), size(2800.0, 1250.0, None)];
    let alone = sizes.map(|own| plan(&pieces, &[own], 5.0).bought());
    let both = plan(&pieces, &sizes, 5.0);
    assert!(both.bought() <= alone[0].min(alone[1]));
}

/// Nobody waits half a minute for a plan. For many pieces less is tried, which the plan says,
/// and still every piece is there. 40 by 40 sizes from 300 to 1470 by 200 to 980.
#[test]
fn very_many_different_pieces_get_a_simple_plan() {
    let sizes = [size(2500.0, 1250.0, None)];
    let pieces = |rows: u32| {
        let all = (0..rows * 40).map(|at| {
            let (along, across) = (at / 40, at % 40);
            (
                1,
                [
                    300.0 + f64::from(along) * 30.0,
                    200.0 + f64::from(across) * 20.1,
                ],
            )
        });
        all.collect::<Vec<_>>()
    };
    let done = plan(&pieces(40), &sizes, 5.0);
    let placed: usize = done.boards.iter().map(|board| board.pieces.len()).sum();
    assert_eq!(
        (placed, done.unplaced.len(), done.is_simple),
        (1600, 0, true)
    );
    assert!(!plan(&pieces(2), &sizes, 5.0).is_simple);
}

/// What stands in the row to order is the number of boards of that size, and the total is that of all.
#[test]
fn the_table_says_how_many_to_order() {
    let done = plan(&[(3, [2500.0, 600.0])], &[size(2500.0, 1250.0, None)], 5.0);
    let group = GroupBoards {
        material: "OSB/3".to_owned(),
        thickness: 22.0,
        plan: done,
    };
    let table = board_table(&[group], Language::German);
    let order = table.rows.iter().position(|row| row.kind != RowKind::Data);
    let order = &table.rows[order.unwrap()];
    assert_eq!(order.kind, RowKind::Subtotal { first: 0, level: 0 });
    assert_eq!(order.cells[2], Cell::Integer(2));
    assert_eq!(order.cells[3], Cell::Text("2500 × 1250".to_owned()));
    // Three pieces of 1.5 m2 on 6.25 m2: 28 % is waste.
    assert!(matches!(order.cells[6], Cell::Number { value, .. } if (value - 28.0).abs() < 1e-9));
    assert_eq!(
        table.rows[0].cells[4],
        Cell::Text("2 × (2500 × 600)".to_owned())
    );
    assert_eq!(table.rows[0].cells[5], Cell::Text("2500 × 40".to_owned()));
    assert_eq!(table.totals[2], Cell::Integer(2));
}
