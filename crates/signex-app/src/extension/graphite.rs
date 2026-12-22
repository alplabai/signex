//! The app's Graphite kit pieces an extension draws with (#3903), so a
//! panel or surface looks like the app without copying them. Each module
//! mirrors the app path it re-exports from and holds only the items named:
//! the same functions and types, so they look and behave the same.

/// Kit widgets and faces.
pub mod kit {
    /// A one-line notice, a card, the canvas chip shell, a chip, a key cap,
    /// an icon button, a captioned preview frame and the ghost button face,
    /// at the kit's root as the app names them; and the floating card face
    /// of the app's menus and popovers (#4190), as `floating_card`.
    pub use crate::kit::button::ghost;
    pub use crate::kit::callout::callout;
    pub use crate::kit::card::card;
    pub use crate::kit::chip::{chip, icon_chip};
    pub use crate::kit::chrome_faces::strips::floating_card_face as floating_card;
    pub use crate::kit::icon_button::icon_button_of;
    pub use crate::kit::key_cap::key_cap;
    pub use crate::kit::preview_frame::preview_frame;
    pub use crate::kit::surface::canvas_chip_shell;

    /// A list box, the status pill shown in its rows and a toned pill.
    pub mod list_box {
        pub use crate::kit::list_box::{list_box, status_pill, tone_pill};
    }

    /// The face of a selectable row: square, or with rounded corners.
    pub mod row_button {
        pub use crate::kit::row_button::{DEFAULT_RADIUS, style, style_with_radius};
    }

    /// The canvas legend: cards in a canvas's bottom-left corner, each an
    /// icon and a short text, so an extension's own view draws the same card.
    pub mod canvas_legend {
        pub use crate::kit::canvas_legend::{LegendGlyph, LegendRow, canvas_legend};
    }

    /// A one-line notice with its icon.
    pub mod callout {
        pub use crate::kit::callout::callout;
    }

    /// A segmented control and one of its options.
    pub mod segmented {
        pub use crate::kit::segmented::{Segment, segmented};
    }

    /// A check pip and the mark it shows.
    pub mod check_pip {
        pub use crate::kit::check_pip::{PipMark, check_pip};
    }

    /// The app's primary, secondary, danger, small and small primary button
    /// faces, and a small labelled button.
    pub mod button {
        pub use crate::kit::button::{
            danger, primary, secondary, small, small_labelled, small_primary,
        };
    }

    /// A value field with its unit.
    pub mod unit_field {
        pub use crate::kit::unit_field::unit_field;
    }

    /// The face of a form checkbox.
    pub mod form_face {
        pub use crate::kit::form_face::checkbox_face;
    }

    /// The face of the editor tab's close button (#4125), so an
    /// extension's own tabs close with the editor's look.
    pub mod button_faces {
        pub use crate::kit::button_faces::tab_close;
    }
}

/// Style values the kit pieces take, and the editor's text scale a view
/// reads from [`crate::extension::ViewContext::text_scale`] (#4084).
pub mod styles {
    pub use crate::styles::{DialogIcon, PillTone, Spacing, TextScale, TypeScale};
}

/// The colours of a sheet canvas in a theme.
pub mod project_thumbnail {
    pub use crate::project_thumbnail::sheet_canvas;
}
