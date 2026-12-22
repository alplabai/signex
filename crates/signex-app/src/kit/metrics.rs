//! Every number of the component kit, in px at the 12 px base, each read
//! from the mockup v16 CSS (`components-cx.html`, `signex-mockup.html`).
//! Colours, radii and the spacing scale are not here: they are theme
//! tokens (`ThemeTokens`, `Radii`, `Spacing`). A kit file takes its lengths
//! from this file and nowhere else.

/// `.btn` height.
pub const BUTTON_HEIGHT: f32 = 26.0;
/// `.btn` horizontal padding.
pub const BUTTON_PAD_X: f32 = 10.0;
/// `.btn` gap between icon and label.
pub const BUTTON_GAP: f32 = 5.0;
/// `.btn` leading glyph (`svg.i`) side.
pub const BUTTON_GLYPH: f32 = 12.0;
/// `.field.sel` picker in a tab toolbar (the Output Jobs Profile field).
pub const TOOLBAR_FIELD_WIDTH: f32 = 250.0;
/// `.btn.sm` height.
pub const BUTTON_SMALL_HEIGHT: f32 = 22.0;
/// `.btn.sm` horizontal padding.
pub const BUTTON_SMALL_PAD_X: f32 = 8.0;
/// Width of a button border.
pub const BUTTON_BORDER: f32 = 1.0;

/// `.card` padding, top and bottom (the card itself is the shared
/// `signex_widgets::cards` card).
pub const CARD_PAD_Y: f32 = 12.0;
/// `.card` padding, left and right.
pub const CARD_PAD_X: f32 = 14.0;
/// `.card` border width.
pub const CARD_BORDER: f32 = 1.0;

/// `.chip` height.
pub const CHIP_HEIGHT: f32 = 22.0;
/// `.chip` horizontal padding.
pub const CHIP_PAD_X: f32 = 8.0;

/// Thickness of a divider: the 1px `line-soft` hairline.
pub const DIVIDER_THICKNESS: f32 = crate::styles::HAIRLINE;

/// `.field` height (`--field-h`).
pub const FIELD_HEIGHT: f32 = 26.0;
/// `.field` horizontal padding.
pub const FIELD_PAD_X: f32 = 8.0;
/// `.field` gap between its icon and its input.
pub const FIELD_GAP: f32 = 6.0;
/// `.field` border width.
pub const FIELD_BORDER: f32 = 1.0;
/// Edge of the search icon (`svg.i`).
pub const SEARCH_ICON: f32 = 14.0;
/// A field ending in a key cap: padding after the key cap.
pub const FIELD_PAD_END: f32 = 4.0;
/// A key cap inside a field: padding left and right of its text.
pub const FIELD_KEY_CAP_PAD_X: f32 = 5.0;
/// Width of a key cap's border.
pub const KEY_CAP_BORDER: f32 = 1.0;
/// A field collapsed to its icon button: its width, a little more than the
/// field's height.
pub const FIELD_BUTTON_WIDTH: f32 = 28.0;
/// A field collapsed to its icon button: the gap to the control after it.
pub const FIELD_BUTTON_GAP: f32 = 12.0;

/// `.prm` row height.
pub const FIELD_ROW_HEIGHT: f32 = 23.0;
/// `.prm` label column, in percent of the row.
pub const FIELD_ROW_LABEL_PORTION: u16 = 42;
/// The value column: what is left of the label column.
pub const FIELD_ROW_VALUE_PORTION: u16 = 100 - FIELD_ROW_LABEL_PORTION;
/// Gap between a value and its unit.
pub const FIELD_ROW_UNIT_GAP: f32 = 4.0;
/// Width of the Properties label column: the fixed grid column, so a label
/// such as "Designator" is never clipped by a narrow dock.
pub const PROPERTY_LABEL_WIDTH: f32 = 92.0;
/// The Properties label column: fixed, so a wide dock gives its extra width
/// to the fields (#2347).
pub const PROPERTY_LABEL_COLUMN: iced::Length = iced::Length::Fixed(PROPERTY_LABEL_WIDTH);
/// Space above and below a Properties row.
pub const PROPERTY_ROW_PAD_Y: f32 = 2.0;
/// No space above or below a Properties row that a wrapper already pads.
pub const PROPERTY_ROW_FLUSH: f32 = 0.0;
/// The Properties control column's share beside the fixed label column.
pub const PROPERTY_CONTROL_PORTION: u16 = 5;
/// A read-only value box in a Properties row: padding above and below.
pub const VALUE_BOX_PAD_Y: f32 = 3.0;
/// A read-only value box (and its tooltip card): padding at the sides.
pub const VALUE_BOX_PAD_X: f32 = 6.0;
/// A status pill in a Properties row: padding above and below.
pub const STATUS_PILL_PAD_Y: f32 = 2.0;
/// A status pill in a Properties row: padding at the sides.
pub const STATUS_PILL_PAD_X: f32 = 8.0;
/// A read-only tag (a net name): padding above and below.
pub const TAG_PAD_Y: f32 = 1.0;
/// A read-only tag's corner radius.
pub const TAG_RADIUS: f32 = 8.0;

/// Clear space kept between pane content and the embedded scrollbar.
pub const PANE_SCROLL_GUTTER: f32 = 2.0;

/// The side inset of a dock panel's page: 13 px (Caner, 2026-12-03, #3473),
/// the Properties pages' inset. A whole pixel, so 1 px rules and borders
/// that start at it stay crisp; the large spacing step (about 13.09 px) is
/// fractional.
pub const PANEL_SIDE_INSET: f32 = 13.0;

/// Room a pane keeps at its right edge for the thin scrollbar (#3473): the
/// thumb, a gutter on each side of it and the extra-small gap before the
/// content. The bar floats inside it, so the content ends in the same place
/// whether or not the bar shows. A fixed-width pane adds it to its content
/// width.
pub const PANE_SCROLL_ROOM: f32 = crate::styles::ChromeMetrics::DEFAULT.scroller
    + 2.0 * crate::styles::ChromeMetrics::DEFAULT.scroller_gutter
    + crate::styles::Spacing::DEFAULT.xs;

/// Space above a panel's first row (`.tools` `padding-top`).
pub const INSET_TOP: f32 = 6.0;
/// Space under a panel's last row (`.secbody` `padding-bottom`).
pub const INSET_BOTTOM: f32 = 6.0;

/// `kbd` font size.
pub const KEY_CAP_TEXT: f32 = 10.0;
/// `kbd` horizontal padding.
pub const KEY_CAP_PAD_X: f32 = 4.0;

/// `.st-sum div` padding, top and bottom.
pub const STAT_PAD_Y: f32 = 8.0;
/// `.st-sum div` padding, left and right.
pub const STAT_PAD_X: f32 = 10.0;
/// `.st-sum b` font size.
pub const STAT_VALUE_TEXT: f32 = 20.0;
/// `.st-sum span` font size.
pub const STAT_LABEL_TEXT: f32 = 11.0;

/// `.th` height.
pub const TABLE_HEADER_HEIGHT: f32 = 25.0;
/// `.th` font size.
pub const TABLE_HEADER_TEXT: f32 = 11.5;
/// `.th` padding, left.
pub const TABLE_HEADER_PAD_LEFT: f32 = 6.0;
/// `.th` padding, right.
pub const TABLE_HEADER_PAD_RIGHT: f32 = 8.0;
/// Letter-spacing of an upper-case label (`.card h2`), in em. iced text has
/// no tracking, so it is recorded here and not drawn.
pub const LABEL_TRACKING_EM: f32 = 0.02;

/// Padding of a tooltip, top and bottom: the spacing scale's `xs` (#3477).
pub const TOOLTIP_PAD_Y: f32 = crate::styles::Spacing::DEFAULT.xs;
/// Padding of a tooltip, left and right: the spacing scale's `s` (#3477).
pub const TOOLTIP_PAD_X: f32 = crate::styles::Spacing::DEFAULT.s;
/// Gap between a tooltip and what it points at: the spacing scale's `xs`
/// (#3477).
pub const TOOLTIP_GAP: f32 = crate::styles::Spacing::DEFAULT.xs;

/// `.dlg-foot` gap between its items. Its padding is `--sp-m` by `--sp-l`.
pub const DIALOG_FOOTER_GAP: f32 = 8.0;

/// `.dock-title` height.
pub const PANEL_TITLE_HEIGHT: f32 = 28.0;
/// `.dock-title .t` font size.
pub const PANEL_TITLE_TEXT: f32 = 13.0;
/// Space left of the title text: the title bar's small padding step plus the
/// title's own 10 px, as the dock has always drawn it.
pub const PANEL_TITLE_PAD_LEFT: f32 = crate::styles::Spacing::DEFAULT.s + 10.0;
/// Width of a detached window's close button, which sits flush right.
pub const PANEL_CLOSE_WIDTH: f32 = 40.0;
/// `.dock-tabs` height.
pub const PANEL_TABS_HEIGHT: f32 = 28.0;
/// `.dtab` horizontal padding.
pub const PANEL_TAB_PAD_X: f32 = 10.0;
/// `.tools` bottom padding, under the search field.
pub const PANEL_TOOLS_PAD_BOTTOM: f32 = 4.0;

/// Gap between a row's value and its inline error or reason (`.err` margin).
pub const PROPERTY_NOTE_GAP: f32 = 4.0;

/// `.dlg-head` height.
pub const DIALOG_HEAD_HEIGHT: f32 = 44.0;
/// `.dlg-head` padding, left.
pub const DIALOG_HEAD_PAD_LEFT: f32 = 16.0;
/// `.dlg-head` padding, right.
pub const DIALOG_HEAD_PAD_RIGHT: f32 = 8.0;
/// `.dlg-head` gap between its items.
pub const DIALOG_HEAD_GAP: f32 = 8.0;
/// `.splitter` width between a dialog's body and its preview.
pub const DIALOG_SPLITTER_WIDTH: f32 = 5.0;
/// Share of a split dialog's width for the body.
pub const DIALOG_BODY_PORTION: u16 = 3;
/// Share of a split dialog's width for the preview.
pub const DIALOG_PREVIEW_PORTION: u16 = 2;

/// Width of a small modal, the confirm class (`.dlg` `width:360px`).
pub const MODAL_WIDTH_SMALL: f32 = 360.0;
/// Width of a medium modal, the form class (`.dlg` `width:520px`).
pub const MODAL_WIDTH_MEDIUM: f32 = 520.0;
/// Width of a large modal, the preview class (`.dlg` `width:900px`).
pub const MODAL_WIDTH_LARGE: f32 = 900.0;
/// Edge of the title bar's close button (`.ib`).
pub const MODAL_CLOSE_SIZE: f32 = 24.0;
/// Gap a hard-sized modal keeps from the window edge, so a high OS or
/// interface scale never clips its footer (#1227).
pub const MODAL_WINDOW_MARGIN: f32 = 24.0;

/// `--row`: height of a list or table row.
pub const LIST_ROW_HEIGHT: f32 = 24.0;
/// Indent of a child row under its parent in a table, per level.
pub const TABLE_CHILD_INDENT: f32 = 16.0;
/// Padding above and below the text of a table row that wraps.
pub const TABLE_WRAP_PAD_Y: f32 = 4.0;
/// Room a table row's chevron takes beside the text it leads, beyond its
/// glyph.
pub const TABLE_CHEVRON_GAP: f32 = 4.0;
/// `.tline` gap between toolbar controls.
pub const LIST_TOOLBAR_GAP: f32 = 3.0;
/// `.empty` padding, top and bottom.
pub const EMPTY_PAD_Y: f32 = 24.0;
/// `.empty` padding, left and right (the empty state itself is the shared
/// `signex_widgets::cards` one).
pub const EMPTY_PAD_X: f32 = 14.0;
/// `.empty .big` margin under the title.
pub const EMPTY_TITLE_GAP: f32 = 4.0;
/// `.empty .acts` gap between actions, and the margin above them.
pub const EMPTY_ACTIONS_GAP: f32 = 6.0;

/// `.tile` padding, top and bottom.
pub const COMPACT_PAD_Y: f32 = 4.0;
/// `.tile` padding, left and right.
pub const COMPACT_PAD_X: f32 = 6.0;
/// Lines a compact tile's label may take (`.tile .k.wrap`).
pub const COMPACT_LABEL_LINES: f32 = 2.0;
/// iced's default relative line height; the mockup's wrapped label is 1.2.
pub const COMPACT_LINE: f32 = 1.3;

/// `.st-sum` gap between tiles.
pub const TILE_GRID_GAP: f32 = 8.0;

/// Space above a section's hairline (`.sec` `margin-top`).
pub const SECTION_MARGIN_TOP: f32 = 4.0;
/// Height of the section header row (`.sec` `height`).
pub const SECTION_ROW_HEIGHT: f32 = 26.0;
/// Space under an open section's rows (`.secbody` `padding-bottom`).
pub const SECTION_BODY_PAD_BOTTOM: f32 = 4.0;
/// Side of an icon button (`.ib`).
pub const ICON_BUTTON_SIZE: f32 = 24.0;
/// Space between two icon buttons in a row: none, as the actions of a panel
/// title bar sit edge to edge.
pub const ICON_BUTTON_GAP: f32 = 0.0;
/// Side of the glyph inside an icon button.
pub const ICON_BUTTON_GLYPH: f32 = 14.0;

/// Height of a filter kind toggle (mockup #55 `.ftog`).
pub const FILTER_TOGGLE_HEIGHT: f32 = 28.0;
/// Gap between filter kind toggles: a 32px pitch.
pub const FILTER_TOGGLE_GAP: f32 = 4.0;
/// Side padding inside a filter kind toggle.
pub const FILTER_TOGGLE_PAD_X: f32 = 8.0;
/// Padding around the toggle grid: top, bottom, left (right is `--sp-m`).
pub const FILTER_GRID_PAD_TOP: f32 = 4.0;
pub const FILTER_GRID_PAD_BOTTOM: f32 = 8.0;
pub const FILTER_GRID_PAD_LEFT: f32 = 12.0;

/// Margin around a framed table in a side panel (mockup #57): top, bottom,
/// left; the right is `--sp-m`.
pub const TABLE_FRAME_MARGIN_TOP: f32 = 2.0;
pub const TABLE_FRAME_MARGIN_BOTTOM: f32 = 8.0;
pub const TABLE_FRAME_MARGIN_LEFT: f32 = 12.0;

/// Vertical padding of a label-and-fact row (a harness wire's Type line).
pub const FACT_ROW_PAD_Y: f32 = 4.0;
/// Vertical padding of a caption row under a section's rows.
pub const NOTE_ROW_PAD_Y: f32 = 6.0;
/// Half the extra-small step: the gap of a title over its caption or of a
/// tight list, and the padding of a tight control row or list line.
pub const STEP_XS_HALF: f32 = crate::styles::Spacing::DEFAULT.xs / 2.0;
/// Gap between a caption and the action under it.
pub const CAPTION_GAP: f32 = 2.0;
/// Padding of a small action button in a Properties row.
pub const ACTION_PAD_X: f32 = 8.0;
pub const ACTION_PAD_Y: f32 = 2.0;
/// Above and below a pad table's data row.
pub const PAD_ROW_PAD_Y: f32 = 3.0;

/// A switch row (mockup row 223's `.tg`): its height, and how far a
/// sub-row is indented under its parent.
pub const TOGGLE_ROW_HEIGHT: f32 = 28.0;
pub const TOGGLE_SUB_INDENT: f32 = 16.0;

/// A rule card (mockup row 223's `.gcard`): padding top and bottom, left
/// and right, and the gap between its two lines.
pub const RULE_CARD_PAD_Y: f32 = 6.0;
pub const RULE_CARD_PAD_LEFT: f32 = 8.0;
pub const RULE_CARD_PAD_RIGHT: f32 = 6.0;
pub const RULE_CARD_LINE_GAP: f32 = 3.0;

/// The routing preview drawings (mockup row 223): their view boxes, wide
/// as the dock's content, and their height in captions.
pub const ROUTE_TOP_VIEW_W: f32 = 264.0;
pub const ROUTE_TOP_VIEW_H: f32 = 120.0;
pub const ROUTE_TOP_VIEW_EM: f32 = 12.0;
pub const VIA_SECTION_VIEW_W: f32 = 264.0;
/// The side view's scale: this many view units are this many captions.
/// Its height follows its text bands and rows (`section_geometry`).
pub const VIA_SECTION_VIEW_H: f32 = 120.0;
pub const VIA_SECTION_VIEW_EM: f32 = 12.0;
/// The narrowest fit of a property drawing in a dock, in px per view unit
/// (the drawing 0.9 of its view box wide): its text, which keeps its px
/// size, is then largest against the drawing, so text bands with no known
/// width are sized for it.
pub const NARROWEST_DRAWING_FIT: f32 = 0.9;

/// The Components panel's list: the small buttons and menu items of its
/// popovers and tool line, and the gaps inside its lines.
pub const COMPACT_BUTTON_PAD_X: f32 = 6.0;
pub const COMPACT_BUTTON_PAD_Y: f32 = 1.0;
pub const COMPACT_BUTTON_TALL_PAD_Y: f32 = 2.0;
pub const STEPPER_PAD_X: f32 = 4.0;
pub const MENU_ITEM_PAD_X: f32 = 10.0;
pub const MENU_ITEM_PAD_Y: f32 = 5.0;
pub const MENU_CARD_PAD: f32 = 4.0;
pub const OUTLINE_ACTION_PAD_X: f32 = 8.0;
pub const OUTLINE_ACTION_PAD_Y: f32 = 3.0;
pub const DETAIL_CARD_PAD: f32 = 10.0;
pub const LIST_CELL_PAD_X: f32 = 6.0;
pub const LIST_INLINE_GAP: f32 = 4.0;
pub const LIST_LINE_GAP: f32 = 6.0;
pub const LIST_TITLE_GAP: f32 = 8.0;

/// A menu and its submenu (mockup row 62's `.menu`, row 230's cascade):
/// the height of a row and of a section head, the card's padding, and the
/// gap between a row and its submenu card.
pub const MENU_ROW_HEIGHT: f32 = 26.0;
pub const MENU_HEAD_HEIGHT: f32 = 23.0;
pub const MENU_PAD: f32 = 4.0;
pub const MENU_CASCADE_GAP: f32 = 2.0;
/// An entry row of a dropdown's open list (`kit::dropdown::menu_list`) at
/// `scale`: one body line and the extra-small padding above and below it. A
/// heading row is shorter (a section-size line).
pub const fn menu_list_row_height(scale: crate::styles::TextScale) -> f32 {
    scale.type_scale.body * crate::styles::LINE_HEIGHT + 2.0 * scale.spacing.xs
}
/// Tallest a dropdown's open list grows at `scale`: fifteen entry rows
/// (about 313 px at the default scale), so in a list of plain entries the
/// cap ends on a whole row. A longer list scrolls inside it, so it never
/// runs past a small window; a shorter one keeps its own height.
pub const fn menu_list_max_height(scale: crate::styles::TextScale) -> f32 {
    15.0 * menu_list_row_height(scale)
}
