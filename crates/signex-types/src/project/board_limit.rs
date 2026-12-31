//! The board coordinate limit (#4227): how far from the board file's zero
//! point, in mm on each axis, an edit may leave a stored board point. Each
//! project sets it for its boards; a board in no open project uses the
//! default.
//!
//! The `.snxprj` keeps it as the optional top-level number
//! `board_coordinate_limit_mm`, written only when set, with no format token
//! change: an older build keeps the key in its unknown bag and holds no
//! board to a limit. Like `board_text_font`, it stays in this build's
//! `unknown` bag and is read through the methods here, so adding it changed
//! no `ProjectData` literal. A stored value this build cannot use is kept
//! unread (#4210) and the default is in use. Rules: `docs/PCB_TOOLS.md`,
//! "Board coordinate limit".

use serde_json::Value;

use super::ProjectData;
use super::unread::{UnreadSetting, UnreadValue};

/// The key of the limit in the `.snxprj`.
pub const BOARD_COORDINATE_LIMIT_KEY: &str = "board_coordinate_limit_mm";

/// The limit when a project sets none: 1 m from the zero point per axis.
pub const BOARD_COORDINATE_LIMIT_DEFAULT_MM: f64 = 1000.0;

/// The largest limit a project may set: 5 m per axis.
pub const BOARD_COORDINATE_LIMIT_MAX_MM: f64 = 5000.0;

/// Whether `mm` can be a project's limit: a number above zero and at most
/// [`BOARD_COORDINATE_LIMIT_MAX_MM`].
pub fn is_usable_board_coordinate_limit(mm: f64) -> bool {
    mm.is_finite() && mm > 0.0 && mm <= BOARD_COORDINATE_LIMIT_MAX_MM
}

impl ProjectData {
    /// The limit the project's boards are held to, in mm per axis: the
    /// stored value, or the default when none is stored or it cannot be
    /// used.
    pub fn board_coordinate_limit_mm(&self) -> f64 {
        self.board_coordinate_limit_setting()
            .unwrap_or(BOARD_COORDINATE_LIMIT_DEFAULT_MM)
    }

    /// The stored limit, when one is stored and it can be used.
    pub fn board_coordinate_limit_setting(&self) -> Option<f64> {
        let raw = self.unknown.get(BOARD_COORDINATE_LIMIT_KEY)?;
        raw.as_f64()
            .filter(|mm| is_usable_board_coordinate_limit(*mm))
    }

    /// Store the limit; `None` drops the key, so the default is in use.
    /// Either replaces an unread stored value. The caller refuses a value
    /// [`is_usable_board_coordinate_limit`] refuses.
    pub fn set_board_coordinate_limit(&mut self, mm: Option<f64>) {
        self.restore_board_coordinate_limit(mm, None);
    }

    /// Store `mm`, or drop the key for `None`, and set the unread value.
    fn restore_board_coordinate_limit(&mut self, mm: Option<f64>, unread: Option<UnreadValue>) {
        self.restore_board_coordinate_limit_raw(mm.map(Into::into), unread);
    }

    /// The limit as stored, for an undo snapshot: the number as written
    /// (`2500` stays `2500`), or a `null`.
    pub fn board_coordinate_limit_raw(&self) -> Option<&Value> {
        self.unknown.get(BOARD_COORDINATE_LIMIT_KEY)
    }

    /// Put back a value taken with [`Self::board_coordinate_limit_raw`] and
    /// the unread value the same undo step holds.
    pub fn restore_board_coordinate_limit_raw(
        &mut self,
        raw: Option<Value>,
        unread: Option<UnreadValue>,
    ) {
        let key = BOARD_COORDINATE_LIMIT_KEY;
        match raw {
            Some(raw) => self.unknown.insert(key.to_string(), raw),
            None => self.unknown.remove(key),
        };
        (self.unknown).set_unread(UnreadSetting::BoardCoordinateLimit, unread);
    }
}

/// Move a stored limit this build cannot use out of the bag into the unread
/// values, so it is named on open and a save writes it back as it was.
pub(super) fn keep_unusable_limit(data: &mut ProjectData) {
    let Some(raw) = data.unknown.get(BOARD_COORDINATE_LIMIT_KEY).cloned() else {
        return;
    };
    if raw.is_null() || data.board_coordinate_limit_setting().is_some() {
        return;
    }
    data.unknown.remove(BOARD_COORDINATE_LIMIT_KEY);
    let unread = Some(UnreadValue::of(raw));
    (data.unknown).set_unread(UnreadSetting::BoardCoordinateLimit, unread);
}
