//! The "Designators on paste" preference. The type lives in `signex-types`
//! since the core holds the effective default (`CoreSettings`, #4201); the
//! pick-list label is the shell's.

pub use signex_types::paste_designators::PasteDesignators;

/// The name a pick list shows for `mode`, rendered at view time.
pub fn paste_designators_label(mode: PasteDesignators) -> signex_i18n::MessageId {
    use signex_i18n::ids;
    match mode {
        PasteDesignators::KeepIfFree => ids::PREFERENCES_PASTE_DESIGNATORS_KEEP_IF_FREE,
        PasteDesignators::Keep => ids::PREFERENCES_PASTE_DESIGNATORS_KEEP,
        PasteDesignators::Reset => ids::PREFERENCES_PASTE_DESIGNATORS_RESET,
        PasteDesignators::NextFree => ids::PREFERENCES_PASTE_DESIGNATORS_NEXT_FREE,
    }
}
