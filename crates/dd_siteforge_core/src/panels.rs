//! Focused-panel size. Same rule as the vault file tree.
//!
//! A focused narrow pane may grow to 40% of the body, capped at 56 columns,
//! and must leave 48 columns for the rest. It never shrinks a wider resting
//! size. Below 80 columns it stays at the resting size.

/// Columns to draw while a narrow panel is focused.
///
/// `resting` is the saved or automatic split. The result never shrinks that.
/// Below 80 columns, or when `widen` is off, the panel stays at `resting`.
pub fn focused_panel_cols(body: u16, resting: u16, widen: bool) -> u16 {
    if !widen || body < 80 {
        return resting;
    }
    let aim = u16::try_from((u32::from(body) * 40) / 100).unwrap_or(resting);
    let room = body.saturating_sub(48);
    resting.max(aim.min(56).min(room))
}

/// Rows for a focused list pane.
///
/// About 60% of `stack`, never below `resting`, and never into the `floor`
/// rows reserved for the other panes.
pub fn focused_panel_rows(stack: u16, resting: u16, floor: u16) -> u16 {
    if stack == 0 {
        return 0;
    }
    let aim = u16::try_from((u32::from(stack) * 60) / 100).unwrap_or(resting);
    let room = stack.saturating_sub(floor).max(1);
    resting.max(aim).min(room).min(stack)
}

/// Pixel width for a focused GUI panel. `char_px` is the column advance.
pub fn focused_panel_px(window_px: f32, resting_px: f32, char_px: f32) -> f32 {
    if !(char_px > 0.0) || !window_px.is_finite() || !resting_px.is_finite() {
        return resting_px;
    }
    let body = (window_px / char_px).floor().max(0.0) as u16;
    let resting_cols = (resting_px / char_px).round().max(0.0) as u16;
    let cols = focused_panel_cols(body, resting_cols, true);
    (f32::from(cols) * char_px).max(resting_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_columns_match_the_vault_tree_rule() {
        assert_eq!(focused_panel_cols(80, 20, true), 32);
        assert_eq!(focused_panel_cols(120, 30, true), 48);
        assert_eq!(focused_panel_cols(160, 32, true), 56);
        assert_eq!(focused_panel_cols(120, 50, true), 50);
        assert_eq!(focused_panel_cols(120, 30, false), 30);
        assert_eq!(focused_panel_cols(79, 20, true), 20);
    }

    #[test]
    fn focused_rows_take_about_sixty_percent_and_keep_a_floor() {
        assert_eq!(focused_panel_rows(40, 12, 11), 24);
        assert_eq!(focused_panel_rows(20, 12, 11), 9);
        assert_eq!(focused_panel_rows(0, 12, 4), 0);
    }

    #[test]
    fn focused_pixels_follow_the_column_rule() {
        assert_eq!(focused_panel_px(1280.0, 280.0, 8.0), 448.0);
        assert_eq!(focused_panel_px(600.0, 280.0, 8.0), 280.0);
        assert_eq!(focused_panel_px(960.0, 400.0, 8.0), 400.0);
    }
}
