//! Place-from-library flow handler.
//!
//! The place flow is keyed by `(library_path, table, row_id)`:
//!
//!   1. `PlaceLibraryComponent` validates cheaply and returns a `Task`
//!      running [`resolve_placement_with_footprint`] off the update thread: read the
//!      picked row and its `.snxsym`, convert with `Symbol::to_lib_symbol`.
//!   2. `LibraryComponentResolved` arms a placement session (see
//!      `placement_session.rs`): the part follows the cursor, Space / X / Y
//!      turn it, and each click registers the `LibSymbol` and places a
//!      schematic `Symbol` referencing it as ONE engine batch, so a single
//!      undo removes both. The session stays armed for the next copy.
//!
//! ## `lib_id` scheme
//!
//! `"<library uuid>:<symbol uuid>"` — the identity of the `.snxsym`
//! primitive the row binds, never the row (many rows may share a symbol).
//! It is both `LibSymbol.id` and the placed `Symbol.lib_id`. The embedded
//! body is keyed by its version, `Symbol.body_ref` (`"<lib_id>#<hash>"`), so
//! re-placing an unchanged symbol reuses one `lib_symbols` entry and a
//! changed one adds a second version beside the first.
//!
//! ## IO
//!
//! `update` does none. [`resolve_placement_with_footprint`] runs in `spawn_blocking` and
//! opens its own adapter on the `.snxlib`. The completion carries the sheet
//! that was active when the gesture started and refuses to arm if that
//! sheet is no longer the active one or the library was closed meanwhile:
//! "Place Failed", never a placement into the wrong sheet. It also carries
//! the placement epoch the gesture started under; Esc or a tool change in
//! between bumps it, and a read that finishes after that arms nothing.
//! A sheet written by a newer Signex is read-only: no session is armed. A symbol
//! reference into a *different* library is resolved through the other open
//! libraries (the worker gets an id-to-path map); if that library is not
//! open the failure says so.
//!
//! Drift (#912) is tracked in `library/drift.rs`. A new placement always
//! draws with the library's current symbol. Parts already on the sheet keep
//! the version they were placed with until the user runs Properties >
//! "Update from library", so nothing changes silently.

use iced::Task;
use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use signex_engine::PlacementPayload;
use signex_library::RowId;

use super::super::contracts::Message;
use super::super::state::Signex;
use crate::library::messages::{LibraryMessage, ResolvedPlacement};
use crate::library::place::resolve_placement_with_footprint;
use crate::library::state::{EditorAddress, HeldAction};

impl Signex {
    /// Start a place gesture with the row's default footprint: validate
    /// cheaply, then read the row off the update thread. Always closes the
    /// picker.
    pub(crate) fn handle_place_library_component(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    ) -> Task<Message> {
        handle_place_library_component(self, library_path, table, row_id)
    }

    /// [`Self::handle_place_library_component`] building the part with the
    /// alternate footprint `footprint` (`None`: the row's default, #1234).
    pub(crate) fn handle_place_library_component_with(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        footprint: Option<signex_library::primitive::PrimitiveRef>,
    ) -> Task<Message> {
        handle_place_library_component_with(self, library_path, table, row_id, footprint)
    }

    /// [`Self::handle_place_library_component_with`], `None` when the place
    /// was refused (no sheet or board, library closed) and nothing started.
    pub(crate) fn try_place_library_component_with(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        footprint: Option<signex_library::primitive::PrimitiveRef>,
    ) -> Option<Task<Message>> {
        try_place_library_component_with(self, library_path, table, row_id, footprint)
    }

    /// [`Self::try_place_library_component_with`] for a place that came from
    /// the Components panel (`from_panel`) or elsewhere. A place held behind
    /// the Broken Binding dialog carries the flag, so Skip for now can still
    /// record Recently placed.
    pub(crate) fn try_place_library_component_from(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        footprint: Option<signex_library::primitive::PrimitiveRef>,
        from_panel: bool,
    ) -> Option<Task<Message>> {
        try_place_library_component_from(self, library_path, table, row_id, footprint, from_panel)
    }

    /// Completion of [`resolve_placement_with_footprint`]: attach the part to the cursor.
    pub(crate) fn handle_library_component_resolved(
        &mut self,
        target_sheet: PathBuf,
        arm_epoch: u64,
        library_path: PathBuf,
        result: Result<Box<ResolvedPlacement>, String>,
    ) -> Task<Message> {
        handle_library_component_resolved(self, target_sheet, arm_epoch, library_path, result)
    }

    /// The undocked window that shows `sheet` when the main window's active
    /// sheet is another one: where a follow-up of a gesture started there
    /// has to run.
    pub(crate) fn undocked_window_of_other_sheet(&self, sheet: &Path) -> Option<iced::window::Id> {
        undocked_window_of_other_sheet(self, sheet)
    }

    /// Place the dropped row at its drop point and end the tool, when the
    /// drop still belongs to the armed placement.
    pub(crate) fn commit_pending_drop(&mut self) -> Task<Message> {
        commit_pending_drop(self)
    }

    fn arm_resolved(
        &mut self,
        target_sheet: &Path,
        arm_epoch: u64,
        library_path: &Path,
        result: Result<Box<ResolvedPlacement>, String>,
    ) -> Result<(), String> {
        arm_resolved(self, target_sheet, arm_epoch, library_path, result)
    }

    /// The reference prefix for `resolved` on `target_sheet`: the designator
    /// standard of the project that OWNS the sheet decides by component class,
    /// unless the row carries its own prefix override; without a standard (or for
    /// a loose sheet) the symbol's own letters apply.
    pub(crate) fn placement_prefix_for(
        &self,
        target_sheet: &Path,
        resolved: &ResolvedPlacement,
    ) -> String {
        placement_prefix_for(self, target_sheet, resolved)
    }

    pub(crate) fn report_place_failure(&mut self, detail: signex_i18n::Translatable) {
        report_place_failure(self, detail)
    }
}

fn handle_place_library_component(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
) -> Task<Message> {
    app.handle_place_library_component_with(library_path, table, row_id, None)
}

fn handle_place_library_component_with(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
    footprint: Option<signex_library::primitive::PrimitiveRef>,
) -> Task<Message> {
    app.try_place_library_component_with(library_path, table, row_id, footprint)
        .unwrap_or_else(Task::none)
}

fn try_place_library_component_with(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
    footprint: Option<signex_library::primitive::PrimitiveRef>,
) -> Option<Task<Message>> {
    app.try_place_library_component_from(library_path, table, row_id, footprint, false)
}

fn try_place_library_component_from(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
    footprint: Option<signex_library::primitive::PrimitiveRef>,
    from_panel: bool,
) -> Option<Task<Message>> {
    app.library.picker = None;
    // A newer pick supersedes any read still in flight, even one that
    // fails the checks below.
    app.interaction_state.placement_epoch += 1;
    // A dangling symbol or footprint asks first, once the place could
    // start at all; Skip for now starts it.
    let address = EditorAddress::new(library_path.clone(), table.clone(), row_id);
    let can_start = app.has_active_pcb() || app.document_state.active_path.is_some();
    let held = HeldAction::Place {
        address: address.clone(),
        footprint,
        from_panel,
    };
    if can_start && app.hold_for_broken_binding(&address, held) {
        return None;
    }
    // On a board the part goes on as its footprint (#2364).
    if app.has_active_pcb() {
        return app.start_board_part_placement(library_path, table, row_id, footprint);
    }
    let Some(target_sheet) = app.document_state.active_path.clone() else {
        app.report_place_failure(signex_i18n::ids::NOTICE_PLACE_NO_SHEET.into());
        return None;
    };
    if app.library.library_at(&library_path).is_none() {
        app.report_place_failure(
            signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PLACE_LIBRARY_CLOSED)
                .arg("path", library_path.display().to_string()),
        );
        return None;
    }
    let arm_epoch = app.interaction_state.placement_epoch;
    let path = library_path.clone();
    let open_libraries: Vec<(uuid::Uuid, PathBuf)> = app
        .library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect();
    Some(Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                resolve_placement_with_footprint(&path, &table, row_id, footprint, &open_libraries)
            })
            .await
            .unwrap_or_else(|e| Err(format!("place worker failed: {e}")))
        },
        move |result| {
            Message::Library(LibraryMessage::LibraryComponentResolved {
                target_sheet: target_sheet.clone(),
                arm_epoch,
                library_path: library_path.clone(),
                result: result.map(Box::new),
            })
        },
    ))
}

fn handle_library_component_resolved(
    app: &mut Signex,
    target_sheet: PathBuf,
    arm_epoch: u64,
    library_path: PathBuf,
    result: Result<Box<ResolvedPlacement>, String>,
) -> Task<Message> {
    // The read was started in an undocked window: it comes back untagged,
    // and finishes in that window so the sheet it arms on is the shown one.
    if let Some(window) = app.undocked_window_of_other_sheet(&target_sheet) {
        return app.run_in_window_document(window, |app| {
            app.handle_library_component_resolved(target_sheet, arm_epoch, library_path, result)
        });
    }
    let drop = app
        .library
        .components_panel
        .pending_drop
        .take()
        .filter(|(epoch, _)| *epoch == arm_epoch);
    if let Err(detail) = app.arm_resolved(&target_sheet, arm_epoch, &library_path, result) {
        app.report_place_failure(crate::app::state::untranslated(detail));
        return Task::none();
    }
    // Closed sheets' numbers arrive off-thread; the ghost refreshes then.
    let scan = app.start_designator_scan(&target_sheet);
    let Some(drop) = drop else {
        return scan;
    };
    // A row dropped on the canvas commits at the drop point in this one
    // gesture. It waits for the scan when the closed sheets' numbers are
    // not known yet, so it cannot reuse a designator one of them holds.
    app.library.components_panel.pending_drop = Some(drop);
    if !app.designators_current(&target_sheet) {
        return scan;
    }
    Task::batch([app.commit_pending_drop(), scan])
}

fn undocked_window_of_other_sheet(app: &Signex, sheet: &Path) -> Option<iced::window::Id> {
    if app.document_state.active_path.as_deref() == Some(sheet) {
        return None;
    }
    app.undocked_canvas_window(sheet)
}

fn commit_pending_drop(app: &mut Signex) -> Task<Message> {
    let Some((epoch, (x, y))) = app.library.components_panel.pending_drop.take() else {
        return Task::none();
    };
    if epoch != app.interaction_state.placement_epoch || app.interaction_state.placement.is_none() {
        return Task::none();
    }
    // The scan may have just landed: number the part from it.
    app.refresh_placement_reference();
    let (x, y) = app.snap_to_grid(x, y);
    let task = app.handle_placement_click(x, y);
    app.cancel_placement_session();
    task
}

fn arm_resolved(
    app: &mut Signex,
    target_sheet: &Path,
    arm_epoch: u64,
    library_path: &Path,
    result: Result<Box<ResolvedPlacement>, String>,
) -> Result<(), String> {
    if arm_epoch != app.interaction_state.placement_epoch {
        // Esc, a right-click, a tool change or a newer pick came in while
        // the row was being read: this gesture is no longer wanted, so
        // even its failure is not worth a notice.
        return Ok(());
    }
    let resolved = *result?;
    if app.library.library_at(library_path).is_none() {
        return Err(format!(
            "Library {} was closed before the part could be placed.",
            library_path.display()
        ));
    }
    if app.document_state.active_path.as_deref() != Some(target_sheet)
        || !app.document_state.engines.contains_key(target_sheet)
    {
        return Err(format!(
            "The sheet {} is no longer active; {} was not placed.",
            target_sheet.display(),
            resolved.internal_pn
        ));
    }
    if app
        .document_state
        .engines
        .get(target_sheet)
        .is_some_and(|e| e.document().unknown.newer_minor_source.is_some())
    {
        return Err(format!(
            "The sheet {} was written by a newer Signex and is read-only in this build; {} was not placed.",
            target_sheet.display(),
            resolved.internal_pn
        ));
    }
    let prefix = app.placement_prefix_for(target_sheet, &resolved);
    let reference = app.next_designator_in_sheet(target_sheet, &prefix);
    // The symbol's pictures wait to be copied into the project (#4367).
    app.note_library_pictures(target_sheet, &resolved.internal_pn, &resolved.pictures);
    app.arm_placement_session(
        part_payload(resolved, reference),
        target_sheet,
        crate::app::state::PlacementKind::Part { prefix },
    );
    Ok(())
}

fn placement_prefix_for(app: &Signex, target_sheet: &Path, resolved: &ResolvedPlacement) -> String {
    let project = app.document_state.document_project(target_sheet);
    if let Some(p) = project.filter(|p| p.data.has_unreadable_annotation()) {
        crate::diagnostics::log_warning(format!(
            "The designator standard in {} cannot be read by this version of Signex; it is \
                 kept unchanged, and the library symbol's designator letters are used.",
            p.path.display()
        ));
    }
    if let Some(raw) = resolved.prefix_override.as_deref()
        && let Err(why) = signex_types::designator::normalize_prefix_override(raw)
    {
        crate::diagnostics::log_warning(format!(
            "The designator prefix override {raw:?} of {} is ignored: {why}.",
            resolved.internal_pn
        ));
    }
    signex_types::designator::resolve_prefix(
        project.and_then(|p| p.data.designator_standard()),
        Some(&resolved.class),
        resolved.prefix_override.as_deref(),
        &resolved.prefix,
    )
}

fn report_place_failure(app: &mut Signex, detail: signex_i18n::Translatable) {
    crate::diagnostics::log_warning(format!(
        "Place from library failed: {}",
        detail.render_en_us()
    ));
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::new(
        signex_i18n::ids::NOTICE_PLACE_FAILED,
        detail,
    ));
}

/// The part `resolved` names, numbered `reference`, as a payload at the
/// origin: what the cursor holds and what `place_component` places (#2199).
pub(crate) fn part_payload(resolved: ResolvedPlacement, reference: String) -> PlacementPayload {
    let mut placed = placed_symbol(
        &resolved,
        reference,
        signex_types::schematic::Point::new(0.0, 0.0),
    );
    // A new placement always draws with the library's current symbol; a
    // sheet that holds an older version keeps it for the parts placed from
    // it (#2209).
    let body = resolved.lib_symbol;
    placed.body_ref = body.body_ref();
    // Designator and value at the symbol's stored spots, the rest autoplaced
    // (#4157). A power port's text is fixed to the port and takes no spot.
    let spots = if resolved.is_power {
        signex_types::schematic::FieldAnchors::default()
    } else {
        resolved.field_anchors
    };
    signex_engine::place_fields_at_library_spots(&mut placed, &body, spots);
    let mut fragment = signex_types::schematic::SchematicSheet::default();
    fragment.lib_symbols.insert(placed.body_ref.clone(), body);
    fragment.symbols.push(placed);
    PlacementPayload::new(fragment)
}

/// The schematic `Symbol` for a resolved row. Field set mirrors
/// the placement path, plus the three library-identity slots.
fn placed_symbol(
    resolved: &ResolvedPlacement,
    reference: String,
    at: signex_types::schematic::Point,
) -> signex_types::schematic::Symbol {
    use signex_types::schematic::{HAlign, Point, SCHEMATIC_TEXT_MM, TextProp, VAlign};
    let text_at = |dy: f64| TextProp {
        position: Point::new(at.x, at.y + dy),
        rotation: 0.0,
        font_size: SCHEMATIC_TEXT_MM,
        justify_h: HAlign::Center,
        justify_v: VAlign::default(),
        hidden: false,
        font_family: None,
        style: Default::default(),
    };
    signex_types::schematic::Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: resolved.lib_id.clone(),
        reference,
        value: resolved.value.clone(),
        is_power: resolved.is_power,
        net_tie: resolved.net_tie && !resolved.is_power,
        position: at,
        unit: 1,
        ref_text: Some(text_at(-2.54)),
        val_text: Some(text_at(2.54)),
        fields_autoplaced: true,
        library_id: Some(resolved.library_id),
        row_id: Some(resolved.row_id),
        library_version: resolved.library_version.clone(),
        library_stamp: Some(resolved.stamp.clone()),
        footprint: resolved.footprint.clone(),
        fields: crate::library::part_sync::identity_fields(&resolved.fields),
        ..Default::default()
    }
}

#[cfg(test)]
mod net_tie_tests {
    use super::*;

    fn resolved(net_tie: bool, is_power: bool) -> ResolvedPlacement {
        let row = uuid::Uuid::from_u128(0x1277_00b0);
        ResolvedPlacement {
            lib_id: "L:NT".into(),
            lib_symbol: signex_types::schematic::power_port_lib_symbol("L:NT"),
            library_id: uuid::Uuid::from_u128(0x1277_00a0),
            row_id: row,
            library_version: "1.0.0".into(),
            stamp: signex_types::schematic::RowStamp::new(row),
            internal_pn: "NT-0402".into(),
            value: "NetTie".into(),
            is_power,
            net_tie,
            prefix: "NT".into(),
            class: "generic".into(),
            prefix_override: None,
            footprint: "NetTie_0402".into(),
            datasheet: String::new(),
            fields: Vec::new(),
            field_anchors: Default::default(),
            pictures: Vec::new(),
        }
    }

    fn placed(net_tie: bool, is_power: bool) -> bool {
        let payload = part_payload(resolved(net_tie, is_power), "NT1".into());
        payload.lone_symbol().expect("one part").net_tie
    }

    /// #1277: a part placed from a library symbol of type Net Tie is a net
    /// tie; any other is not, and a power port never is.
    #[test]
    fn a_placement_carries_the_library_symbols_net_tie_type() {
        assert!(placed(true, false));
        assert!(!placed(false, false));
        assert!(!placed(true, true));
    }

    /// #4157: a library power port places as it did, its fields autoplaced
    /// and not user placed, whatever spots its symbol stores; another part
    /// with the same spots starts with its fields there.
    #[test]
    fn a_power_port_takes_no_stored_field_spot() {
        let spots = signex_types::schematic::FieldAnchors {
            reference: Some(signex_types::schematic::Point::new(-2.54, 5.08)),
            value: Some(signex_types::schematic::Point::new(2.54, 5.08)),
        };
        let place = |is_power: bool, field_anchors: signex_types::schematic::FieldAnchors| {
            let row = ResolvedPlacement {
                field_anchors,
                ..resolved(false, is_power)
            };
            let payload = part_payload(row, "NT1".into());
            payload.lone_symbol().expect("one part").clone()
        };
        let mut port = place(true, spots);
        let plain = place(true, Default::default());
        assert!(!port.fields_user_placed);
        // Its fresh id aside, the same port as one whose symbol stores no spot.
        port.uuid = plain.uuid;
        assert_eq!(port, plain);
        assert!(place(false, spots).fields_user_placed);
    }
}
