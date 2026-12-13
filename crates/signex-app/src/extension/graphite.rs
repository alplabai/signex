//! The app's Graphite kit pieces an extension draws with (#3903), so a
//! panel or surface looks like the app without copying them. Each module
//! mirrors the app path it re-exports from and holds only the items named:
//! the same functions and types, so they look and behave the same.

/// Kit widgets and faces.
pub mod kit {
    /// A list box and the status pill shown in its rows.
    pub mod list_box {
        pub use crate::kit::list_box::{list_box, status_pill};
    }

    /// The face of a selectable row.
    pub mod row_button {
        pub use crate::kit::row_button::style;
    }

    /// A one-line notice with its icon.
    pub mod callout {
        pub use crate::kit::callout::callout;
    }

    /// One option of a segmented control.
    pub mod segmented {
        pub use crate::kit::segmented::Segment;
    }

    /// The mark a check pip shows.
    pub mod check_pip {
        pub use crate::kit::check_pip::PipMark;
    }

    /// The app's primary, secondary and danger button faces.
    pub mod button {
        pub use crate::kit::button::{danger, primary, secondary};
    }
}

/// Style values the kit pieces take.
pub mod styles {
    pub use crate::styles::{DialogIcon, PillTone};
}

/// The colours of a sheet canvas in a theme.
pub mod project_thumbnail {
    pub use crate::project_thumbnail::sheet_canvas;
}
