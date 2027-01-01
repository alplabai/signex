//! The F5 net colour palette and the custom net colour picker (#2528): the
//! message handler, the rows the palette lists and the picker's Hex field.
//!
//! A palette colour is an edit of the active sheet like a pen click: the
//! wires and junctions of the net under each of its labels and power ports
//! take the colour through [`Signex::commit_net_colors`], one undo step per
//! pick.

use super::super::super::*;
use crate::app::handlers::canvas::net_color_click::wires_through;
use crate::app::mutation_gateway::MutationOutcome;
use crate::app::state::commands::net_colors::net_elements_in;
use crate::app::state::{NetColorToast, NetColorsCleared};
use signex_i18n::{ids, t};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
use signex_types::theme::Color;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The colours of a palette row's chooser.
pub(crate) const CHOOSER_COLORS: [(u8, u8, u8); 10] = [
    (0xE0, 0x54, 0x54),
    (0xE0, 0xB0, 0x4A),
    (0x78, 0xC2, 0x6A),
    (0x42, 0xB8, 0xE0),
    (0x6F, 0x77, 0xE0),
    (0xB0, 0x6F, 0xE0),
    (0xE0, 0x6F, 0xB0),
    (0xC2, 0xA0, 0x78),
    (0x78, 0xC2, 0xA0),
    (0xA0, 0xA0, 0xA0),
];

/// Rows the palette window is sized for before its list scrolls.
const VISIBLE_ROWS: usize = 12;

/// Width of the palette card and of the window it opens in (mockup row 71).
pub(crate) const PALETTE_WIDTH: f32 = 360.0;

/// How long the Clear toast shows (mockup row 71): the shared toast's time.
const CLEAR_TOAST: std::time::Duration = crate::app::toast::TOAST_DURATION;

/// One palette row: a net label text and the colour its net shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PaletteRow {
    pub net: String,
    pub color: Option<Color>,
}

fn is_net_label(label: &Label) -> bool {
    matches!(
        label.label_type,
        LabelType::Net | LabelType::Global | LabelType::Hierarchical
    )
}

/// The points that name each net of `sheet`, by name: its net labels
/// (net, global and hierarchical) and the power-port pin tips that name a net
/// (`signex_net::name_carrying_tips`, so neither a power flag nor a
/// contact-only pin does). A net named only by a power port is listed too
/// (mockup row 71).
fn net_name_anchors(sheet: &SchematicSheet) -> BTreeMap<String, Vec<Point>> {
    let mut anchors: BTreeMap<String, Vec<Point>> = BTreeMap::new();
    for label in sheet.labels.iter().filter(|l| is_net_label(l)) {
        anchors
            .entry(label.text.clone())
            .or_default()
            .push(label.position);
    }
    for (tip, net) in signex_net::name_carrying_tips(sheet) {
        anchors.entry(net.to_owned()).or_default().push(tip);
    }
    anchors
}

/// The anchors of `net` in `anchors`, none when the sheet does not name it.
fn anchors_of<'a>(anchors: &'a BTreeMap<String, Vec<Point>>, net: &str) -> &'a [Point] {
    anchors.get(net).map(Vec::as_slice).unwrap_or_default()
}

/// The net names the palette lists for `sheet`: its net label texts and its
/// power ports' nets, each once, by name.
#[cfg(test)]
pub(crate) fn palette_net_names(sheet: &SchematicSheet) -> Vec<String> {
    net_name_anchors(sheet).into_keys().collect()
}

/// The wires and junctions of every net a label or power port named `net`
/// sits on.
pub(crate) fn net_label_elements(sheet: &SchematicSheet, net: &str) -> Vec<uuid::Uuid> {
    let mut ids: Vec<uuid::Uuid> = Vec::new();
    let anchors = net_name_anchors(sheet);
    for p in anchors_of(&anchors, net) {
        for id in net_elements_in(sheet, p.x, p.y) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// The rows the palette lists for `sheet`: names containing `filter` (any
/// case), coloured nets first, then by name.
#[cfg(test)]
pub(crate) fn palette_rows(sheet: &SchematicSheet, filter: &str) -> Vec<PaletteRow> {
    palette_list(sheet, filter).rows
}

/// What the palette draws: the rows its filter keeps and how many nets the
/// sheet lists, filter or not, from one derivation of the sheet's nets.
pub(crate) struct PaletteList {
    pub total: usize,
    pub rows: Vec<PaletteRow>,
}

/// The palette's [`PaletteList`] for `sheet` under `filter`.
#[cfg(test)]
pub(crate) fn palette_list(sheet: &SchematicSheet, filter: &str) -> PaletteList {
    filtered(&sheet_palette_rows(sheet), filter)
}

/// Every net the palette lists for `sheet`, coloured nets first, then by
/// name. A net shows the colour of the wire under the first of its labels
/// and power ports that sits on a coloured one: a colour covers the whole
/// net, so one wire tells. The wires under every anchor are found in one
/// pass ([`wires_through`]).
pub(crate) fn sheet_palette_rows(sheet: &SchematicSheet) -> Vec<PaletteRow> {
    let anchors = net_name_anchors(sheet);
    let points: Vec<Point> = anchors.values().flatten().copied().collect();
    let through = if sheet.net_colors.is_empty() {
        vec![None; points.len()]
    } else {
        wires_through(sheet, &points)
    };
    let mut next = 0;
    let mut rows: Vec<PaletteRow> = anchors
        .into_iter()
        .map(|(net, own)| {
            let wires = &through[next..next + own.len()];
            next += own.len();
            PaletteRow {
                color: (wires.iter().flatten())
                    .find_map(|wire| sheet.net_colors.get(wire).copied()),
                net,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.color
            .is_some()
            .cmp(&a.color.is_some())
            .then_with(|| a.net.cmp(&b.net))
    });
    rows
}

/// The [`PaletteList`] of `rows` (a sheet's, as [`sheet_palette_rows`] lists
/// them) under `filter`: names containing it, in any case. Filtering keeps
/// the rows' order.
pub(crate) fn filtered(rows: &[PaletteRow], filter: &str) -> PaletteList {
    let needle = filter.trim().to_lowercase();
    PaletteList {
        total: rows.len(),
        rows: (rows.iter())
            .filter(|row| needle.is_empty() || row.net.to_lowercase().contains(&needle))
            .cloned()
            .collect(),
    }
}

/// Height of the palette window's content for `rows` nets: the filter, the
/// rows up to [`VISIBLE_ROWS`] (or the empty card) and the footer.
pub(crate) fn palette_window_height(rows: usize) -> f32 {
    use crate::styles::{ChromeMetrics, Spacing, TypeScale};
    let (m, sp, ts) = (ChromeMetrics::DEFAULT, Spacing::DEFAULT, TypeScale::DEFAULT);
    let filter = m.field + 2.0 * sp.m;
    let list = if rows == 0 {
        // The empty-state card: title, body and its padding.
        (ts.label + ts.dense) * crate::styles::LINE_HEIGHT + sp.s + 2.0 * sp.l + sp.m
    } else {
        rows.min(VISIBLE_ROWS) as f32 * m.row + 2.0 * sp.s
    };
    filter + list + crate::styles::dense_footer_height()
}

/// Whether `event` is a press of any mouse button or a finger.
pub(crate) fn is_pointer_press(event: &iced::Event) -> bool {
    matches!(
        event,
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_))
            | iced::Event::Touch(iced::touch::Event::FingerPressed { .. })
    )
}

/// `c` as a `#RRGGBB` hex code.
pub(crate) fn hex_of(c: iced::Color) -> String {
    let t = theme_color_of(c);
    format!("#{:02X}{:02X}{:02X}", t.r, t.g, t.b)
}

/// The colour a typed hex code names: six hex digits, `#` optional. `None`
/// for anything else.
pub(crate) fn parse_hex(text: &str) -> Option<iced::Color> {
    let [r, g, b] = crate::panels::parse_typed_hex(text)?;
    Some(crate::kit::surface::rgba8(r, g, b, 1.0))
}

/// The opaque document colour of an iced colour.
pub(crate) fn theme_color_of(c: iced::Color) -> Color {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::new(channel(c.r), channel(c.g), channel(c.b), 255)
}

/// Every palette row of the open sheet at `sheet`, unfiltered.
fn rows_of_sheet(app: &Signex, sheet: &Path) -> Option<Arc<[PaletteRow]>> {
    let engine = app.document_state.engines.get(sheet)?;
    Some((app.ui_state.document_memos).palette_rows(engine.revision(), engine.document()))
}

impl Signex {
    /// Every palette row of the active sheet, unfiltered: derived once per
    /// revision of the sheet and shared by the palette's list, its title
    /// bar count, its window size and the custom picker (#3740).
    fn palette_sheet_rows(&self) -> Option<Arc<[PaletteRow]>> {
        rows_of_sheet(self, self.sheet_in_view()?)
    }

    /// The colour `net` shows on the active sheet: the colour of a wire
    /// under one of its labels or power ports.
    pub(crate) fn palette_net_color(&self, net: &str) -> Option<Color> {
        let rows = self.palette_sheet_rows()?;
        rows.iter()
            .find(|row| row.net == net)
            .and_then(|row| row.color)
    }

    /// The palette rows of the active sheet, filtered by the palette state.
    #[cfg(test)]
    pub(crate) fn palette_rows(&self) -> Vec<PaletteRow> {
        self.document_state
            .active_engine()
            .map(|engine| palette_rows(engine.document(), &self.ui_state.net_color_palette.filter))
            .unwrap_or_default()
    }

    /// The active sheet's palette list under the palette's filter.
    pub(crate) fn palette_list(&self) -> PaletteList {
        self.palette_sheet_rows()
            .map(|rows| filtered(&rows, &self.ui_state.net_color_palette.filter))
            .unwrap_or(PaletteList {
                total: 0,
                rows: Vec::new(),
            })
    }

    /// How many nets the active sheet lists, filter or not.
    pub(crate) fn palette_net_count(&self) -> usize {
        self.palette_sheet_rows().map_or(0, |rows| rows.len())
    }

    /// Per-net colour override + F5-palette handler (namespaced family,
    /// ADR-0001 D3).
    pub(crate) fn dispatch_net_color_message(&mut self, msg: NetColorMsg) -> Task<Message> {
        match msg {
            NetColorMsg::Open => {
                self.ui_state.net_color_palette_open = true;
                // Each open starts unfiltered with no chooser, also after the
                // window was closed by its title bar.
                *self.ui_state.net_color_palette = Default::default();
                self.handle_detach_modal(crate::app::state::ModalId::NetColorPalette)
            }
            NetColorMsg::Close => {
                self.ui_state.net_color_palette_open = false;
                *self.ui_state.net_color_palette = Default::default();
                self.close_detached_modal(crate::app::state::ModalId::NetColorPalette)
            }
            NetColorMsg::Set { net, color } => {
                let sheet = self.sheet_in_view().map(Path::to_path_buf);
                let outcome = self.set_palette_net_color(sheet.as_deref(), &net, color);
                match sheet {
                    Some(sheet) if color.is_none() && outcome == MutationOutcome::Changed => {
                        self.show_clear_toast(sheet, NetColorsCleared::Net(net))
                    }
                    _ => Task::none(),
                }
            }
            NetColorMsg::CustomShow(show) => {
                let custom = &mut self.ui_state.net_color_custom;
                if show && !custom.show {
                    custom.draft_at_open = custom.draft;
                }
                // Cancel: the pick is not offered again on the next open.
                if !show && custom.show {
                    custom.draft = custom.draft_at_open;
                }
                custom.show = show;
                if !show {
                    custom.net = None;
                    custom.sheet = None;
                    custom.hex = None;
                }
                Task::none()
            }
            NetColorMsg::CustomDraft(c) => {
                self.ui_state.net_color_custom.draft = c;
                self.ui_state.net_color_custom.hex = None;
                Task::none()
            }
            NetColorMsg::CustomSubmit(c) => {
                self.submit_custom_net_color(c);
                Task::none()
            }
            NetColorMsg::CustomChannel(chan, s) => {
                self.set_custom_channel(chan, &s);
                Task::none()
            }
            NetColorMsg::FilterChanged(text) => {
                self.ui_state.net_color_palette.filter = text;
                Task::none()
            }
            NetColorMsg::RowOpened(net) => {
                let chooser = &mut self.ui_state.net_color_palette.chooser;
                *chooser = if chooser.as_deref() == Some(net.as_str()) {
                    None
                } else {
                    Some(net)
                };
                Task::none()
            }
            NetColorMsg::ChooserDismissed => {
                self.ui_state.net_color_palette.chooser = None;
                Task::none()
            }
            NetColorMsg::PressedInWindow(window) => {
                let palette = self.detached_window_of(crate::app::state::ModalId::NetColorPalette);
                if palette != Some(window) {
                    self.ui_state.net_color_palette.chooser = None;
                }
                Task::none()
            }
            NetColorMsg::CustomOpenedFor(net) => {
                self.ui_state.net_color_palette.chooser = None;
                let seed = self
                    .palette_net_color(&net)
                    .map(|c| crate::kit::surface::rgba8(c.r, c.g, c.b, 1.0));
                let sheet = self.sheet_in_view().map(Path::to_path_buf);
                let custom = &mut self.ui_state.net_color_custom;
                if !custom.show {
                    custom.draft_at_open = custom.draft;
                }
                if let Some(seed) = seed {
                    custom.draft = seed;
                }
                custom.net = Some(net);
                custom.sheet = sheet;
                custom.hex = None;
                custom.show = true;
                Task::none()
            }
            NetColorMsg::CustomHexChanged(text) => {
                if let Some(c) = parse_hex(&text) {
                    self.ui_state.net_color_custom.draft = c;
                }
                self.ui_state.net_color_custom.hex = Some(text);
                Task::none()
            }
            NetColorMsg::ClearedAll => self.clear_all_from_palette(),
            NetColorMsg::ToastUndone => self.undo_from_clear_toast(),
            NetColorMsg::ToastExpired(revision) => {
                let toast = &mut self.ui_state.net_color_palette.toast;
                if toast.as_ref().is_some_and(|t| t.revision == revision) {
                    *toast = None;
                }
                Task::none()
            }
        }
    }

    /// The palette's Clear all colours: clear the active sheet and say what
    /// was cleared in the toast.
    fn clear_all_from_palette(&mut self) -> Task<Message> {
        self.ui_state.net_color_palette.chooser = None;
        let Some(sheet) = self.sheet_in_view().map(Path::to_path_buf) else {
            return Task::none();
        };
        let nets = self.coloured_palette_nets(&sheet);
        if self.run_clear_all_net_colors(Some(&sheet)).sheets == 0 {
            return Task::none();
        }
        let cleared = match nets {
            0 => NetColorsCleared::Unlabelled,
            n => NetColorsCleared::Nets(n),
        };
        self.show_clear_toast(sheet, cleared)
    }

    /// The toast's Undo: the same Undo as Edit > Undo, run only while the
    /// clear is still its sheet's newest edit. The toast closes either way.
    fn undo_from_clear_toast(&mut self) -> Task<Message> {
        let can_undo = self.net_color_toast_can_undo();
        self.ui_state.net_color_palette.toast = None;
        if !can_undo {
            return Task::none();
        }
        self.cancel_move_pick();
        let rerun = self.step_main_window_history(true);
        Task::batch([rerun, self.finish_update()])
    }

    /// How many listed nets (labelled or named by a power port) show a
    /// colour on `sheet`.
    fn coloured_palette_nets(&self, sheet: &Path) -> usize {
        rows_of_sheet(self, sheet).map_or(0, |rows| {
            rows.iter().filter(|row| row.color.is_some()).count()
        })
    }

    /// Show the toast for a clear just made on `sheet`, and time it out after
    /// [`CLEAR_TOAST`] unless a newer toast replaced it.
    fn show_clear_toast(&mut self, sheet: PathBuf, cleared: NetColorsCleared) -> Task<Message> {
        let Some(engine) = self.document_state.engines.get(&sheet) else {
            return Task::none();
        };
        let revision = engine.revision();
        self.ui_state.net_color_palette.toast = Some(NetColorToast {
            cleared,
            sheet,
            revision,
        });
        crate::app::toast::expire_after(
            CLEAR_TOAST,
            Message::NetColor(NetColorMsg::ToastExpired(revision)),
        )
    }

    /// Whether the toast's Undo would take back its clear: the toast's sheet
    /// is active and the clear is still its newest edit.
    pub(crate) fn net_color_toast_can_undo(&self) -> bool {
        let Some(toast) = self.ui_state.net_color_palette.toast.as_ref() else {
            return false;
        };
        self.sheet_in_view() == Some(toast.sheet.as_path())
            && (self.document_state.engines)
                .get(&toast.sheet)
                .is_some_and(|engine| engine.revision() == toast.revision)
    }

    /// Colour `net` on `sheet`, the one in view (`color` of `None` clears
    /// it), in one undo step, and close the row's chooser. What the commit
    /// did; `Unchanged` when no label of `net` sits on a wire.
    fn set_palette_net_color(
        &mut self,
        sheet: Option<&Path>,
        net: &str,
        color: Option<Color>,
    ) -> MutationOutcome {
        self.ui_state.net_color_palette.chooser = None;
        let elements = sheet
            .and_then(|sheet| self.document_state.engines.get(sheet))
            .map(|engine| net_label_elements(engine.document(), net))
            .unwrap_or_default();
        // An alpha of 0 clears. A refusal (a read-only sheet) is already
        // said in Messages by the commit.
        let outcome = if elements.is_empty() {
            MutationOutcome::Unchanged
        } else {
            let paint = color.unwrap_or(Color::new(0, 0, 0, 0));
            self.commit_net_colors(&elements, paint).0
        };
        let applied = !elements.is_empty() && outcome != MutationOutcome::Failed;
        // The per-name record follows the sheet: an empty or refused commit
        // leaves it.
        match color {
            Some(c) if applied => {
                self.ui_state.net_colors.insert(net.to_owned(), c);
            }
            None if applied => {
                self.ui_state.net_colors.remove(net);
            }
            _ => {}
        }
        // Every window showing a sheet repaints, the undocked ones too (#1350).
        for canvas in self.interaction_state.all_schematic_canvases_mut() {
            canvas.clear_content_cache();
        }
        outcome
    }

    /// The custom picker's Use Color: colour the picker's net when it came
    /// from a palette row, else arm the net-colour pen with the colour. A
    /// row's net is coloured only on the sheet it was opened on.
    fn submit_custom_net_color(&mut self, c: iced::Color) {
        let custom = &mut self.ui_state.net_color_custom;
        custom.show = false;
        custom.draft = c;
        custom.hex = None;
        let color = theme_color_of(c);
        let sheet = custom.sheet.take();
        if let Some(net) = custom.net.take() {
            if sheet.as_deref() != self.sheet_in_view() {
                let i18n = &self.ui_state.i18n;
                crate::diagnostics::log_warning(
                    t!(i18n, ids::DIALOG_NET_COLOR_SHEET_CHANGED, "net" => net.as_str())
                        .into_string(),
                );
                return;
            }
            self.set_palette_net_color(sheet.as_deref(), &net, Some(color));
            return;
        }
        self.cancel_placement_session();
        self.ui_state.pending_net_color = Some(color);
        self.interaction_state.active_canvas_mut().pending_net_color = Some(color);
    }

    /// One R/G/B field of the custom picker. Parsed as u8: values above 255
    /// (however large) clamp to 255. Input that does not parse (the empty
    /// string while the user types) keeps the channel's previous value, so
    /// a half-typed edit never zeroes the channel.
    fn set_custom_channel(&mut self, chan: crate::app::contracts::Channel, text: &str) {
        let Ok(parsed) = text.trim().parse::<u64>() else {
            return;
        };
        let v = parsed.min(255) as f32 / 255.0;
        let custom = &mut self.ui_state.net_color_custom;
        custom.hex = None;
        match chan {
            crate::app::contracts::Channel::R => custom.draft.r = v,
            crate::app::contracts::Channel::G => custom.draft.g = v,
            crate::app::contracts::Channel::B => custom.draft.b = v,
        }
    }
}
