use super::{chain_fit, offset_to_show, rows_above, rows_below, rows_tail, ChainFit, ROW_PITCH};

#[test]
fn a_row_in_view_keeps_the_scroll_where_it_is() {
    assert_eq!(offset_to_show(64.0, 92.0, 32.0, 96.0), 32.0);
    assert_eq!(offset_to_show(0.0, 28.0, 0.0, 96.0), 0.0);
}

#[test]
fn a_row_above_or_below_the_view_scrolls_just_into_it() {
    // Above: its top goes to the top edge.
    assert_eq!(offset_to_show(32.0, 60.0, 96.0, 96.0), 32.0);
    // Below: its bottom goes to the bottom edge.
    let top = 7.0 * ROW_PITCH;
    let bottom = top + 28.0;
    assert_eq!(offset_to_show(top, bottom, 0.0, 96.0), bottom - 96.0);
    // Never past the start.
    assert_eq!(offset_to_show(-4.0, 24.0, 10.0, 96.0), 0.0);
}

#[test]
fn the_fade_counts_the_rows_below_the_view() {
    let content = 10.0 * ROW_PITCH;
    assert_eq!(rows_below(content, 0.0, 3.0 * ROW_PITCH), 7);
    assert_eq!(
        rows_below(content, 0.0, 2.5 * ROW_PITCH),
        8,
        "a cut row counts"
    );
    assert_eq!(rows_below(content, 7.0 * ROW_PITCH, 3.0 * ROW_PITCH), 0);
    assert_eq!(rows_below(content, 0.0, content), 0);
}

#[test]
fn one_effect_row_keeps_the_tail_pinned() {
    let above = 100.0;
    let tail = 80.0;
    let gap = 6.0;
    let height = above + gap + tail + ROW_PITCH;
    assert_eq!(
        chain_fit(above, tail, gap, height, 1),
        ChainFit::Pinned { effects: ROW_PITCH }
    );
    assert_eq!(
        chain_fit(above, tail, gap, height + 40.0, 4),
        ChainFit::Pinned {
            effects: ROW_PITCH + 40.0
        }
    );
}

#[test]
fn a_budget_under_one_row_scrolls_the_column() {
    let above = 100.0;
    let tail = 80.0;
    let gap = 6.0;
    let height = above + gap + tail + ROW_PITCH - 1.0;
    assert_eq!(chain_fit(above, tail, gap, height, 1), ChainFit::Column);
    assert_eq!(chain_fit(above, tail, gap, 10.0, 2), ChainFit::Column);
}

#[test]
fn no_effects_pin_until_the_tail_itself_overflows() {
    assert_eq!(
        chain_fit(100.0, 80.0, 6.0, 180.0, 0),
        ChainFit::Pinned { effects: 0.0 }
    );
    assert_eq!(chain_fit(100.0, 80.0, 6.0, 179.0, 0), ChainFit::Column);
}

#[test]
fn the_compressor_row_is_counted_where_it_sits() {
    // No compressor input row above the effects, and no output row in the
    // tail.
    assert_eq!(rows_above(true, true, false, true, false, 1, false), 4);
    assert_eq!(rows_tail(1, false, true, true, true), 5);
    // Input adds one above; Output adds one to the tail.
    assert_eq!(rows_above(true, true, true, true, false, 1, false), 5);
    assert_eq!(rows_tail(1, true, true, true, true), 6);
    // After effects is a row of the effects group: one effect plus the
    // compressor fills two rows of the scroll.
    let height = 100.0 + 6.0 + 80.0 + 2.0 * ROW_PITCH;
    assert_eq!(
        chain_fit(100.0, 80.0, 6.0, height, 2),
        ChainFit::Pinned {
            effects: 2.0 * ROW_PITCH
        }
    );
}
