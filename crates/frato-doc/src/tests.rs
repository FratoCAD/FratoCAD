use std::sync::Arc;

use frato_command::Message;

use super::*;

#[derive(Debug, Clone, PartialEq, Default)]
struct Doc {
    name: String,
    count: i32,
    big: Arc<Vec<u8>>,
}

fn msg(text: &str) -> Message {
    Message::new(text, format!("{text} (de)"))
}

fn set_count(history: &mut History<Doc>, value: i32) {
    let _: Result<(), ()> = history.edit(msg("count"), |d| {
        d.count = value;
        Ok(())
    });
}

#[test]
fn undo_and_redo_walk_the_named_steps() {
    let mut h = History::new(Doc::default());
    for (name, value) in [("first", 1), ("second", 2)] {
        let _: Result<(), ()> = h.edit(msg(name), |d| {
            d.count = value;
            Ok(())
        });
    }
    let names = |h: &History<Doc>| {
        (
            h.undo_name().map(|m| m.en.clone()),
            h.redo_name().map(|m| m.de.clone()),
        )
    };
    assert_eq!(names(&h), (Some("second".into()), None));
    assert!(h.undo().is_some());
    assert_eq!(h.state().count, 1);
    assert_eq!(
        names(&h),
        (Some("first".into()), Some("second (de)".into()))
    );
    assert!(h.undo().is_some());
    assert_eq!(h.state().count, 0);
    assert!(h.undo().is_none());
    assert!(h.redo().is_some());
    assert!(h.redo().is_some());
    assert_eq!(h.state().count, 2);
    assert!(h.redo().is_none());
}

#[test]
fn failed_edit_changes_nothing() {
    let mut h = History::new(Doc::default());
    set_count(&mut h, 5);
    let revision = h.revision();
    let result: Result<(), &str> = h.edit(msg("bad"), |d| {
        d.count = 99;
        d.name.push_str("half done");
        Err("no")
    });
    assert_eq!(result, Err("no"));
    assert_eq!(h.state().count, 5);
    assert!(h.state().name.is_empty());
    assert_eq!(h.revision(), revision);
    assert_eq!(h.undo_len(), 1);
}

#[test]
fn equal_state_records_no_step() {
    let mut h = History::new(Doc::default());
    set_count(&mut h, 0);
    let _: Result<(), ()> = h.edit(msg("noop"), |_| Ok(()));
    assert!(!h.can_undo());
    assert_eq!(h.revision(), 0);
    assert!(!h.modified());
}

#[test]
fn snapshots_share_big_data() {
    let mut h = History::new(Doc {
        big: Arc::new(vec![1; 1000]),
        ..Doc::default()
    });
    let before = h.snapshot();
    set_count(&mut h, 1);
    assert!(Arc::ptr_eq(&before.big, &h.state().big));
}

fn typing(h: &mut History<Doc>, key: &str, value: i32) {
    let _: Result<(), ()> = h.edit_merging(msg("typing"), key, |d| {
        d.count = value;
        Ok(())
    });
}

#[test]
fn same_key_merges_into_one_step() {
    let mut h = History::new(Doc::default());
    typing(&mut h, "a", 1);
    typing(&mut h, "a", 2);
    typing(&mut h, "a", 3);
    assert_eq!(h.undo_len(), 1);
    assert_eq!(h.revision(), 3);
    h.undo();
    assert_eq!(h.state().count, 0);
}

#[test]
fn other_key_or_plain_edit_ends_merge() {
    let mut h = History::new(Doc::default());
    typing(&mut h, "a", 1);
    typing(&mut h, "b", 2);
    assert_eq!(h.undo_len(), 2);
    set_count(&mut h, 10);
    typing(&mut h, "b", 11);
    assert_eq!(h.undo_len(), 4);
}

#[test]
fn undo_redo_and_explicit_call_end_merge() {
    let mut h = History::new(Doc::default());
    typing(&mut h, "a", 1);
    h.undo();
    h.redo();
    typing(&mut h, "a", 2);
    assert_eq!(h.undo_len(), 2);
    h.end_merge();
    typing(&mut h, "a", 3);
    assert_eq!(h.undo_len(), 3);
}

#[test]
fn failed_or_equal_merge_edit_keeps_merge_open() {
    let mut h = History::new(Doc::default());
    typing(&mut h, "a", 1);
    let _: Result<(), ()> = h.edit_merging(msg("x"), "a", |_| Err(()));
    typing(&mut h, "a", 1);
    typing(&mut h, "a", 2);
    assert_eq!(h.undo_len(), 1);
}

#[test]
fn revision_grows_with_undo_and_redo() {
    let mut h = History::new(Doc::default());
    assert_eq!(h.revision(), 0);
    set_count(&mut h, 1);
    assert_eq!(h.revision(), 1);
    h.undo();
    assert_eq!(h.revision(), 2);
    h.redo();
    assert_eq!(h.revision(), 3);
    assert!(h.undo().is_some());
    assert!(h.undo().is_none());
    assert_eq!(h.revision(), 4);
}

#[test]
fn saved_marker_follows_undo_redo_and_a_new_file() {
    let mut h = History::new(Doc::default());
    assert!(!h.modified());
    set_count(&mut h, 1);
    assert!(h.modified());
    h.undo();
    assert!(!h.modified());
    h.redo();
    assert!(h.modified());
    h.mark_saved();
    assert!(!h.modified());
    set_count(&mut h, 2);
    assert!(h.modified());
    h.undo();
    assert!(!h.modified());
    h.undo();
    assert!(h.modified());
    h.redo();
    assert!(!h.modified());
    // A document that was never written is modified until it is.
    let mut fresh = History::new_unsaved(Doc::default());
    assert!(fresh.modified());
    fresh.mark_saved();
    assert!(!fresh.modified());
}

#[test]
fn saved_state_dropped_by_new_edit_stays_modified() {
    let mut h = History::new(Doc::default());
    set_count(&mut h, 1);
    h.mark_saved();
    h.undo();
    assert!(h.modified());
    // The saved state (count 1) sits in redo; a new edit drops it.
    assert!(h.can_redo());
    set_count(&mut h, 5);
    assert!(!h.can_redo());
    h.undo();
    assert_eq!(h.state().count, 0);
    assert!(h.modified());
}

#[test]
fn saved_state_dropped_by_limit_stays_modified() {
    let mut h = History::new(Doc::default()).with_limit(2);
    h.mark_saved();
    set_count(&mut h, 1);
    set_count(&mut h, 2);
    set_count(&mut h, 3);
    assert_eq!(h.undo_len(), 2);
    h.undo();
    h.undo();
    assert_eq!(h.state().count, 1);
    assert!(!h.can_undo());
    assert!(h.modified());
}

#[test]
fn merging_after_save_does_not_alter_the_saved_state() {
    let mut h = History::new(Doc::default());
    typing(&mut h, "a", 1);
    h.mark_saved();
    typing(&mut h, "a", 2);
    assert_eq!(h.undo_len(), 2);
    assert!(h.modified());
    h.undo();
    assert_eq!(h.state().count, 1);
    assert!(!h.modified());
}

#[test]
fn limit_drops_oldest_and_zero_disables_undo() {
    let mut h = History::new(Doc::default()).with_limit(3);
    for i in 1..=10 {
        set_count(&mut h, i);
    }
    assert_eq!(h.undo_len(), 3);
    let mut undone = 0;
    while h.undo().is_some() {
        undone += 1;
    }
    assert_eq!(undone, 3);
    assert_eq!(h.state().count, 7);

    while h.redo().is_some() {}
    h.set_limit(2);
    assert_eq!(h.undo_len(), 2);

    let mut none = History::new(Doc::default()).with_limit(0);
    set_count(&mut none, 1);
    assert!(!none.can_undo());
    assert_eq!(none.state().count, 1);
    assert!(none.modified());
}

#[test]
fn a_state_keeps_its_number_through_undo_and_redo_and_no_other_gets_it() {
    let mut history = History::new(Doc::default());
    let set = |history: &mut History<Doc>, value: i32| {
        set_count(history, value);
        history.state_id()
    };
    let start = history.state_id();
    let one = set(&mut history, 1);
    history.undo();
    assert_eq!(history.state_id(), start);
    history.redo();
    assert_eq!(history.state_id(), one);
    history.undo();
    // The same content by another edit is another state.
    assert!(![start, one].contains(&set(&mut history, 1)));
}
