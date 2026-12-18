//! Symbol-editor + SCH-library-panel state mutators — the helper
//! methods behind the `SchLibrary*` and `SymEditor*` dock-panel
//! messages. Each resolves the active `.snxsym` tab, mutates its
//! `SymbolDocument`, marks the tab dirty, and clears the canvas
//! cache; the dispatcher in `mod.rs` routes the panel messages here.
//!
//! Pure code motion out of the former `sch_library.rs` god-file
//! (ADR-0001 #163); zero behaviour change.

use super::*;

/// Guard a typed Properties value: `nan` / `inf` never reaches geometry.
/// A refusal is reported to the Messages panel and the edit is dropped.
pub(super) fn finite_or_refuse(value: f64, what: &str) -> bool {
    if value.is_finite() {
        return true;
    }
    crate::diagnostics::log_warning(format!(
        "{what} edit refused: {value} is not a finite number"
    ));
    false
}

/// [`finite_or_refuse`], then the field's own rule (#2792): a value it cannot
/// store is reported and the edit dropped, never pulled to a bound.
fn storable_or_refuse(key: crate::panels::NumericFieldKey, value: f64, what: &str) -> bool {
    if !finite_or_refuse(value, what) {
        return false;
    }
    let accepted = key.accepts(value);
    if !accepted {
        crate::diagnostics::log_warning(format!("{what} edit refused: {value} is out of range"));
    }
    accepted
}

impl Signex {
    /// Resolve the active `.snxsym` tab → its containing `.snxlib`,
    /// run `mutator` on the library's display settings, then clear
    /// the active editor's canvas cache so the change paints
    /// immediately. Silently no-ops on lone-file edits or when
    /// no Symbol editor is active.
    pub(super) fn sym_editor_mutate_display<F>(&mut self, mutator: F) -> bool
    where
        F: FnOnce(&mut crate::library::state::LibraryDisplaySettings),
    {
        sym_editor_mutate_display(self, mutator)
    }

    /// Run `edit` on the active Symbol editor as one recorded undo step
    /// (coalesced per `key`, see `SymbolDocument::record_edit`), then
    /// run the standard dirty / refresh cycle. `edit` returns whether it
    /// changed anything. Silently no-ops when no Symbol editor is active,
    /// so callers need no match of their own.
    pub(super) fn sym_editor_record_edit(
        &mut self,
        key: Option<crate::app::documents::FieldEditKey>,
        edit: impl FnOnce(&mut crate::app::SymbolDocument) -> bool,
    ) -> bool {
        sym_editor_record_edit(self, key, edit)
    }

    /// Helper — apply a closure to the pin at `pin_idx` on the active
    /// Symbol editor as one undo step. Returns silently when no Symbol
    /// editor is active or the index is out of range.
    pub(super) fn sym_editor_mutate_pin<F>(
        &mut self,
        pin_idx: usize,
        key: Option<&'static str>,
        mutator: F,
    ) -> bool
    where
        F: FnOnce(&mut signex_library::SymbolPin),
    {
        sym_editor_mutate_pin(self, pin_idx, key, mutator)
    }

    /// Helper — apply a closure to the active symbol (`Symbol`) as one
    /// undo step. Used by Properties Component section edits
    /// (designator / comment / description / type / mirrored).
    pub(super) fn sym_editor_mutate_symbol<F>(
        &mut self,
        key: Option<&'static str>,
        mutator: F,
    ) -> bool
    where
        F: FnOnce(&mut signex_library::Symbol),
    {
        sym_editor_mutate_symbol(self, key, mutator)
    }

    /// Helper — apply a closure to the graphic at `idx` on the active
    /// Symbol editor as one undo step. Sibling of
    /// [`sym_editor_mutate_pin`] for per-shape Properties edits. Silently
    /// returns when no Symbol editor is active or the index is out of
    /// range. `key` is the field edited; it is scoped to `idx` here.
    pub(super) fn sym_editor_mutate_graphic<F>(
        &mut self,
        idx: usize,
        key: Option<(&'static str, u128)>,
        mutator: F,
    ) -> bool
    where
        F: FnOnce(&mut signex_library::SymbolGraphic),
    {
        sym_editor_mutate_graphic(self, idx, key, mutator)
    }

    // ── Graphic-fill colour picker (transient UI state) ─────────────
    // These mirror the child-sheet colour-picker state transitions:
    // opening one picker closes the other; "advanced" flips the open
    // picker into the HSV overlay; cancel closes it. Only set / clear
    // mark the tab dirty — open / close / cancel are UI-only.

    /// Toggle the placed graphic's fill picker open / closed. Opening it
    /// closes any local-colour picker. No dirty.
    pub(super) fn sym_editor_toggle_graphic_fill_picker(&mut self, idx: usize) -> bool {
        sym_editor_toggle_graphic_fill_picker(self, idx)
    }

    /// Expand the graphic's fill picker into the HSV / RGB overlay. No
    /// dirty.
    pub(super) fn sym_editor_open_graphic_fill_advanced(&mut self, idx: usize) -> bool {
        sym_editor_open_graphic_fill_advanced(self, idx)
    }

    /// Close the graphic's fill picker without committing. No dirty.
    pub(super) fn sym_editor_cancel_graphic_fill_picker(&mut self) -> bool {
        sym_editor_cancel_graphic_fill_picker(self)
    }

    /// Set (or clear, when `color` is `None`) the placed graphic's fill
    /// and close the picker. Dirties + clears the canvas cache.
    pub(super) fn sym_editor_set_graphic_fill(
        &mut self,
        idx: usize,
        color: Option<[u8; 4]>,
    ) -> bool {
        sym_editor_set_graphic_fill(self, idx, color)
    }

    /// Mark the graphic at `idx` No fill, or take the mark off (#2511). The
    /// mark clears the colour: a shape is either filled or unfilled.
    pub(super) fn sym_editor_set_graphic_no_fill(&mut self, idx: usize, no_fill: bool) -> bool {
        sym_editor_set_graphic_no_fill(self, idx, no_fill)
    }

    // ── Symbol-level local-colour pickers (transient UI state) ──────

    /// Toggle a local-colour slot's picker open / closed. Opening it
    /// closes any graphic-fill picker. No dirty.
    pub(super) fn sym_editor_toggle_local_color_picker(
        &mut self,
        slot: crate::app::LocalColorSlot,
    ) -> bool {
        sym_editor_toggle_local_color_picker(self, slot)
    }

    /// Expand a local-colour slot's picker into the HSV / RGB overlay.
    /// No dirty.
    pub(super) fn sym_editor_open_local_color_advanced(
        &mut self,
        slot: crate::app::LocalColorSlot,
    ) -> bool {
        sym_editor_open_local_color_advanced(self, slot)
    }

    /// Close the local-colour picker without committing. No dirty.
    pub(super) fn sym_editor_cancel_local_color_picker(&mut self) -> bool {
        sym_editor_cancel_local_color_picker(self)
    }

    /// Set (or clear, when `color` is `None`) a symbol-level local
    /// colour and close the picker. Dirties + clears the canvas cache.
    pub(super) fn sym_editor_set_local_color(
        &mut self,
        slot: crate::app::LocalColorSlot,
        color: Option<[u8; 4]>,
    ) -> bool {
        sym_editor_set_local_color(self, slot, color)
    }

    /// SCH Library panel: select a placed graphic so the right-dock
    /// Properties panel renders its per-shape fields. Mirrors
    /// [`sym_editor_select_pin`].
    pub(super) fn sym_editor_select_graphic(&mut self, idx: usize) -> bool {
        sym_editor_select_graphic(self, idx)
    }

    /// SCH Library panel: switch the editor's `active_part` to `part`.
    /// `0` is the special Part Zero (shared pins). Clamps `part` to
    /// `[0, max_part]` so a stale tree click can't park the editor
    /// outside the symbol's actual range.
    pub(super) fn sym_editor_select_part(&mut self, part: u8) -> bool {
        sym_editor_select_part(self, part)
    }

    pub(super) fn sym_editor_select_pin(&mut self, pin_idx: usize) -> bool {
        sym_editor_select_pin(self, pin_idx)
    }

    pub(super) fn sym_editor_set_pin_electrical(
        &mut self,
        pin_idx: usize,
        value: signex_library::PinDirection,
    ) -> bool {
        sym_editor_set_pin_electrical(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_orientation(
        &mut self,
        pin_idx: usize,
        value: signex_library::PinOrientation,
    ) -> bool {
        sym_editor_set_pin_orientation(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_x(&mut self, pin_idx: usize, value: f64) -> bool {
        sym_editor_set_pin_x(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_y(&mut self, pin_idx: usize, value: f64) -> bool {
        sym_editor_set_pin_y(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_number(&mut self, pin_idx: usize, value: String) -> bool {
        sym_editor_set_pin_number(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_name(&mut self, pin_idx: usize, value: String) -> bool {
        sym_editor_set_pin_name(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_pin_length(&mut self, pin_idx: usize, value: f64) -> bool {
        sym_editor_set_pin_length(self, pin_idx, value)
    }

    pub(super) fn sym_editor_set_graphic_field(
        &mut self,
        idx: usize,
        field: crate::panels::GraphicFieldId,
        value: f64,
    ) -> bool {
        sym_editor_set_graphic_field(self, idx, field, value)
    }

    pub(super) fn sym_editor_set_symbol_name(&mut self, value: String) -> bool {
        sym_editor_set_symbol_name(self, value)
    }

    fn mark_active_symbol_tab_dirty(&mut self) {
        mark_active_symbol_tab_dirty(self)
    }

    pub(super) fn sch_library_select_symbol(&mut self, idx: usize) -> bool {
        sch_library_select_symbol(self, idx)
    }

    pub(super) fn sch_library_add_symbol(&mut self) -> bool {
        sch_library_add_symbol(self)
    }

    /// Borrow-mut the active tab's `SymbolDocument`, if the
    /// active tab is a Symbol editor or its Pin table tab. Returns `None`
    /// for any other tab kind so the SCH Library handlers can exit fast.
    pub(super) fn active_symbol_editor_mut(&mut self) -> Option<&mut crate::app::SymbolDocument> {
        active_symbol_editor_mut(self)
    }
}

fn sym_editor_mutate_display<F>(app: &mut Signex, mutator: F) -> bool
where
    F: FnOnce(&mut crate::library::state::LibraryDisplaySettings),
{
    let Some(path) = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| match &t.kind {
            crate::app::TabKind::SymbolEditor(p) => Some(p.clone()),
            _ => None,
        })
    else {
        return true;
    };
    let fold = app.identity_fold_for(&path);
    if let Some(lib) = app.library.containing_library_mut_with(&path, fold) {
        mutator(&mut lib.display);
    }
    if let Some(editor) = app.document_state.symbol_editors.get_mut(&path) {
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn sym_editor_record_edit(
    app: &mut Signex,
    key: Option<crate::app::documents::FieldEditKey>,
    edit: impl FnOnce(&mut crate::app::SymbolDocument) -> bool,
) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    // A file that opened repaired takes no edit until it is saved (#3129).
    if editor.draft.is_read_only() {
        crate::library::editor::symbol::refuse_read_only(editor);
        app.refresh_panel_ctx();
        return true;
    }
    let applied = editor.record_edit(key, |editor| {
        let before = editor.primitive().clone();
        if !edit(editor) {
            return false;
        }
        // An edit that left the symbol as it was (the same value typed
        // again, or a keystroke that was refused) is not an edit: no
        // undo step, no dirty flag.
        if *editor.primitive() == before {
            return false;
        }
        // Pin text a save could not store is refused here, where it
        // was typed or pasted, not at save (#3129).
        let refusal =
            crate::library::editor::symbol::new_unstorable_pin_text(&before, editor.primitive());
        if let Some(refusal) = refusal {
            *editor.primitive_mut() = before;
            crate::library::editor::symbol::refuse_pin_text(editor, refusal);
            return false;
        }
        editor.gui.pin_text_refusal = None;
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    });
    if applied {
        app.mark_active_symbol_tab_dirty();
    }
    app.refresh_panel_ctx();
    true
}

fn sym_editor_mutate_pin<F>(
    app: &mut Signex,
    pin_idx: usize,
    key: Option<&'static str>,
    mutator: F,
) -> bool
where
    F: FnOnce(&mut signex_library::SymbolPin),
{
    app.sym_editor_record_edit(key.map(|k| (k, pin_idx as u128)), |editor| {
        let Some(pin) = editor.primitive_mut().pins.get_mut(pin_idx) else {
            return false;
        };
        mutator(pin);
        true
    })
}

fn sym_editor_mutate_symbol<F>(app: &mut Signex, key: Option<&'static str>, mutator: F) -> bool
where
    F: FnOnce(&mut signex_library::Symbol),
{
    app.sym_editor_record_edit(key.map(|k| (k, 0)), |editor| {
        mutator(editor.primitive_mut());
        true
    })
}

fn sym_editor_mutate_graphic<F>(
    app: &mut Signex,
    idx: usize,
    key: Option<(&'static str, u128)>,
    mutator: F,
) -> bool
where
    F: FnOnce(&mut signex_library::SymbolGraphic),
{
    let key = key.map(|(name, field)| (name, ((idx as u128) << 8) | field));
    app.sym_editor_record_edit(key, |editor| {
        let Some(g) = editor.primitive_mut().graphics.get_mut(idx) else {
            return false;
        };
        mutator(g);
        true
    })
}

fn sym_editor_toggle_graphic_fill_picker(app: &mut Signex, idx: usize) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    let was_open = matches!(editor.gui.graphic_fill_picker, Some(p) if p.idx == idx);
    editor.gui.graphic_fill_picker = if was_open {
        None
    } else {
        Some(crate::app::GraphicFillPicker {
            idx,
            advanced: false,
        })
    };
    editor.gui.local_color_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_open_graphic_fill_advanced(app: &mut Signex, idx: usize) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    editor.gui.graphic_fill_picker = Some(crate::app::GraphicFillPicker {
        idx,
        advanced: true,
    });
    editor.gui.local_color_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_cancel_graphic_fill_picker(app: &mut Signex) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    editor.gui.graphic_fill_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_set_graphic_fill(app: &mut Signex, idx: usize, color: Option<[u8; 4]>) -> bool {
    app.sym_editor_record_edit(None, |editor| {
        editor.gui.graphic_fill_picker = None;
        let Some(g) = editor.primitive_mut().graphics.get_mut(idx) else {
            return false;
        };
        g.fill = color;
        // A colour, or a clear back to the unset fill, ends a No fill.
        g.unfilled = false;
        true
    })
}

fn sym_editor_set_graphic_no_fill(app: &mut Signex, idx: usize, no_fill: bool) -> bool {
    app.sym_editor_record_edit(None, |editor| {
        editor.gui.graphic_fill_picker = None;
        let Some(g) = editor.primitive_mut().graphics.get_mut(idx) else {
            return false;
        };
        g.unfilled = no_fill;
        if no_fill {
            g.fill = None;
        }
        true
    })
}

fn sym_editor_toggle_local_color_picker(
    app: &mut Signex,
    slot: crate::app::LocalColorSlot,
) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    let was_open = matches!(editor.gui.local_color_picker, Some(p) if p.slot == slot);
    editor.gui.local_color_picker = if was_open {
        None
    } else {
        Some(crate::app::LocalColorPicker {
            slot,
            advanced: false,
        })
    };
    editor.gui.graphic_fill_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_open_local_color_advanced(
    app: &mut Signex,
    slot: crate::app::LocalColorSlot,
) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    editor.gui.local_color_picker = Some(crate::app::LocalColorPicker {
        slot,
        advanced: true,
    });
    editor.gui.graphic_fill_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_cancel_local_color_picker(app: &mut Signex) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    editor.gui.local_color_picker = None;
    app.refresh_panel_ctx();
    true
}

fn sym_editor_set_local_color(
    app: &mut Signex,
    slot: crate::app::LocalColorSlot,
    color: Option<[u8; 4]>,
) -> bool {
    app.sym_editor_record_edit(None, |editor| {
        editor.gui.local_color_picker = None;
        let sym = editor.primitive_mut();
        match slot {
            crate::app::LocalColorSlot::Fill => sym.local_fill_color = color,
            crate::app::LocalColorSlot::Line => sym.local_line_color = color,
            crate::app::LocalColorSlot::Pin => sym.local_pin_color = color,
        }
        true
    })
}

fn sym_editor_select_graphic(app: &mut Signex, idx: usize) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    if idx >= editor.primitive().graphics.len() {
        return true;
    }
    editor.gui.selected =
        Some(crate::library::editor::symbol::state::SymbolSelection::Graphic(idx));
    editor.gui.canvas_cache.clear();
    app.refresh_panel_ctx();
    true
}

fn sym_editor_select_part(app: &mut Signex, part: u8) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    let max = crate::library::editor::symbol::state::max_part_number(editor.primitive());
    let clamped = if part == 0 { 0 } else { part.min(max).max(1) };
    if editor.draft.active_part == clamped {
        return true;
    }
    editor.draft.active_part = clamped;
    editor.gui.canvas_cache.clear();
    app.refresh_panel_ctx();
    true
}

fn sym_editor_select_pin(app: &mut Signex, pin_idx: usize) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return true;
    };
    if pin_idx >= editor.primitive().pins.len() {
        return true;
    }
    editor.gui.selected = Some(crate::library::editor::symbol::state::SymbolSelection::Pin(
        pin_idx,
    ));
    editor.gui.canvas_cache.clear();
    app.refresh_panel_ctx();
    true
}

fn sym_editor_set_pin_electrical(
    app: &mut Signex,
    pin_idx: usize,
    value: signex_library::PinDirection,
) -> bool {
    app.sym_editor_mutate_pin(pin_idx, None, |pin| pin.electrical = value)
}

fn sym_editor_set_pin_orientation(
    app: &mut Signex,
    pin_idx: usize,
    value: signex_library::PinOrientation,
) -> bool {
    app.sym_editor_mutate_pin(pin_idx, None, |pin| pin.orientation = value)
}

fn sym_editor_set_pin_x(app: &mut Signex, pin_idx: usize, value: f64) -> bool {
    if !finite_or_refuse(value, "Pin X") {
        return true;
    }
    app.sym_editor_mutate_pin(pin_idx, Some("pin_x"), |pin| pin.position[0] = value)
}

fn sym_editor_set_pin_y(app: &mut Signex, pin_idx: usize, value: f64) -> bool {
    if !finite_or_refuse(value, "Pin Y") {
        return true;
    }
    app.sym_editor_mutate_pin(pin_idx, Some("pin_y"), |pin| pin.position[1] = value)
}

fn sym_editor_set_pin_number(app: &mut Signex, pin_idx: usize, value: String) -> bool {
    app.sym_editor_mutate_pin(pin_idx, Some("pin_number"), |pin| pin.number = value)
}

fn sym_editor_set_pin_name(app: &mut Signex, pin_idx: usize, value: String) -> bool {
    app.sym_editor_mutate_pin(pin_idx, Some("pin_name"), |pin| pin.name = value)
}

fn sym_editor_set_pin_length(app: &mut Signex, pin_idx: usize, value: f64) -> bool {
    let key = crate::panels::NumericFieldKey::PinLength(pin_idx);
    if !storable_or_refuse(key, value, "Pin length") {
        return true;
    }
    app.sym_editor_mutate_pin(pin_idx, Some("pin_length"), |pin| pin.length = value)
}

fn sym_editor_set_graphic_field(
    app: &mut Signex,
    idx: usize,
    field: crate::panels::GraphicFieldId,
    value: f64,
) -> bool {
    let key = crate::panels::NumericFieldKey::Graphic { idx, field };
    if !storable_or_refuse(key, value, "Graphic field") {
        return true;
    }
    // Typed edits of one field coalesce into one undo step.
    let coalesce = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        field.hash(&mut hasher);
        u128::from(hasher.finish())
    };
    app.sym_editor_mutate_graphic(idx, Some(("graphic_field", coalesce)), |g| {
        super::apply_graphic_field(g, field, value)
    })
}

fn sym_editor_set_symbol_name(app: &mut Signex, value: String) -> bool {
    app.sym_editor_mutate_symbol(Some("symbol_name"), |symbol| symbol.name = value)
}

fn mark_active_symbol_tab_dirty(app: &mut Signex) {
    // A Pin table tab marks its symbol.
    let Some(path) = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.symbol_document().cloned())
    else {
        return;
    };
    app.document_state.mark_document_dirty(&path);
}

fn sch_library_select_symbol(app: &mut Signex, idx: usize) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        crate::diagnostics::log_warning(
            "SCH Library: select fired without an active Symbol editor",
        );
        return true;
    };
    if idx >= editor.draft.file.symbols.len() {
        crate::diagnostics::log_warning(format!(
            "{}: symbol select index {idx} is out of range ({} symbols)",
            editor.path.display(),
            editor.draft.file.symbols.len()
        ));
        return true;
    }
    if editor.draft.active_idx == idx {
        return true;
    }
    editor.draft.active_idx = idx;
    // Switching symbols resets the unit, selection and viewport so
    // the new symbol does not inherit the previous one's.
    editor.reset_view_for_symbol_switch();
    app.refresh_panel_ctx();
    true
}

fn sch_library_add_symbol(app: &mut Signex) -> bool {
    let Some(editor) = app.active_symbol_editor_mut() else {
        crate::diagnostics::log_warning("SCH Library: add fired without an active Symbol editor");
        return true;
    };
    // A file that opened repaired takes no edit until it is saved (#3129).
    if editor.draft.is_read_only() {
        crate::library::editor::symbol::refuse_read_only(editor);
        app.refresh_panel_ctx();
        return true;
    }
    // Pick a fresh name that doesn't collide with any existing
    // symbol in the file. `NewSymbol`, then `NewSymbol-2`, etc.
    let used: std::collections::HashSet<&str> = editor
        .draft
        .file
        .symbols
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let mut name = "NewSymbol".to_string();
    if used.contains(name.as_str()) {
        for n in 2..=999 {
            let candidate = format!("NewSymbol-{n}");
            if !used.contains(candidate.as_str()) {
                name = candidate;
                break;
            }
        }
    }
    // The add is its own undo step (#760 review): snapshot the whole
    // container first so Undo drops only the new symbol and leaves
    // earlier edits to the other symbols alone.
    let snapshot = editor.snapshot();
    editor.commit_history(snapshot);
    let sym = signex_library::Symbol::empty(name);
    editor.draft.file.symbols.push(sym);
    editor.draft.file.updated = chrono::Utc::now();
    editor.draft.active_idx = editor.draft.file.symbols.len() - 1;
    editor.reset_view_for_symbol_switch();
    let path = editor.path.clone();
    app.document_state.mark_document_dirty(&path);
    app.refresh_panel_ctx();
    true
}

fn active_symbol_editor_mut(app: &mut Signex) -> Option<&mut crate::app::SymbolDocument> {
    let path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.symbol_document().cloned())?;
    // Refused while the editor's library is being deleted.
    if !app.editor_edit_allowed(&path) {
        return None;
    }
    app.document_state.symbol_editors.get_mut(&path)
}
