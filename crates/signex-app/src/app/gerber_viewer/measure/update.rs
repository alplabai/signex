//! Measure's updates. None moves the board's `revision`: the results draw
//! over the cached picture (`draw.rs`), so a pointer move redraws no layer.
//! Copy is the one task: the values go to the clipboard.

use iced::Task;

use super::MeasureMsg;
use super::facts::copy_text;
use crate::app::gerber_viewer::OpenPackage;
use crate::app::{Message, Signex};

impl Signex {
    pub(in crate::app::gerber_viewer) fn dispatch_gerber_measure_message(
        &mut self,
        msg: MeasureMsg,
    ) -> Task<Message> {
        let viewer = &mut self.document_view.gerber_viewer;
        let Some(open) = viewer.open.as_mut() else {
            return Task::none();
        };
        if msg != MeasureMsg::CopyPressed {
            open.measure_update(msg);
            return Task::none();
        }
        match copy_text(&self.ui_state.i18n, viewer.unit, open) {
            Some(text) => iced::clipboard::write(text).discard(),
            None => Task::none(),
        }
    }
}

impl OpenPackage {
    /// Apply `msg` to the measurements of this package. Copy is the app's:
    /// it needs the catalog and the clipboard.
    pub fn measure_update(&mut self, msg: MeasureMsg) {
        let measure = &mut self.measure;
        match msg {
            MeasureMsg::Toggled => measure.toggle(),
            MeasureMsg::ModePicked(mode) => {
                measure.set_mode(mode);
                measure.active = true;
            }
            MeasureMsg::SnapToggled => measure.snap = !measure.snap,
            MeasureMsg::Clicked { at, tolerance } => self.measure_click(at, tolerance),
            MeasureMsg::Moved { at, tolerance } => self.measure_move(at, tolerance),
            MeasureMsg::Cancelled => {
                measure.cancel_pending();
            }
            MeasureMsg::RowPicked(place) => measure.select(place),
            MeasureMsg::DeletePressed => {
                measure.delete_selected();
            }
            MeasureMsg::RowDeletePressed(place) => {
                measure.remove(place);
            }
            MeasureMsg::ClearPressed => measure.clear_all(),
            MeasureMsg::DonePressed => measure.set_active(false),
            MeasureMsg::CopyPressed => {}
        }
    }
}
