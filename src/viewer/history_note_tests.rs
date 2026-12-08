use super::Selection;

#[test]
fn a_result_from_an_earlier_selection_is_no_longer_current() {
    let selection = Selection::default();
    let first = selection.ticket();
    assert!(first.is_current());

    selection.advance();
    let second = selection.ticket();
    assert!(!first.is_current());
    assert!(second.is_current());
}
