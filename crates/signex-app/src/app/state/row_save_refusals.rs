//! What keeps an open component row, or the SPICE model it shows, from being
//! saved (ADR-0006). What the library knows is handed in by the interface:
//! who holds the row's edit lock, which table is being renamed, and where the
//! model lives. The core decides what follows from it and asks for nothing
//! that it was not given.
//!
//! The app side is `dispatch/library/row_locks.rs`, `browser/tables.rs` and
//! `sim_model_save.rs`; `row_saves.rs` holds what the answer to a write
//! leaves behind.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::library::state::EditorAddress;

/// What blocks the row of an open editor: the user who holds its edit lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowHolder<'a> {
    /// Held it when the editor opened.
    SinceTheOpen(&'a str),
    /// Took it while the row was being edited.
    SinceAnEdit(&'a str),
}

/// A row another user holds is not saved.
pub(crate) fn refuse_held_row(holder: Option<RowHolder<'_>>) -> Result<()> {
    match holder {
        None => Ok(()),
        Some(RowHolder::SinceTheOpen(holder)) => {
            bail!("this row is being edited by {holder}; it is open read-only")
        }
        Some(RowHolder::SinceAnEdit(holder)) => {
            bail!("this row's edit lock was lost and {holder} holds it now; your edits are kept")
        }
    }
}

/// Whether the row at `address` waits for the rename of its table.
/// `renaming`: the old name of the table of its library whose rename is being
/// written. The opposite direction is `DocumentState::writes_a_row_of`.
pub(crate) fn is_table_renaming(address: &EditorAddress, renaming: Option<&str>) -> bool {
    renaming == Some(address.table.as_str())
}

/// The open library a SPICE model lives in.
#[derive(Debug)]
pub(crate) struct ModelHome {
    pub(crate) root: PathBuf,
    /// Why it takes no write, if it takes none.
    pub(crate) read_only: Option<anyhow::Error>,
}

/// How a model is written with its row.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ModelWritePlan {
    /// Both live in the library at this root: one write, in the row's turn.
    WithTheRow(PathBuf),
    /// The model's library, at this root, is another one: it takes a turn and
    /// an admission of its own.
    InItsLibrary(PathBuf),
}

/// How the model `name` is written with a row of the library at
/// `row_library`. `home` is `None` when the model's library is not open. The
/// row is not saved without its model, so each refusal is one of both.
pub(crate) fn plan_model_write(
    name: &str,
    row_library: &Path,
    home: Option<ModelHome>,
) -> Result<ModelWritePlan> {
    let Some(ModelHome { root, read_only }) = home else {
        bail!(
            "the SPICE model \"{name}\" lives in a library that is not open, so the \
             component was not saved; open that library and save again"
        );
    };
    if let Some(error) = read_only {
        bail!(
            "the SPICE model \"{name}\" cannot be saved ({error:#}), so the component was \
             not saved"
        );
    }
    Ok(if root == row_library {
        ModelWritePlan::WithTheRow(root)
    } else {
        ModelWritePlan::InItsLibrary(root)
    })
}

/// The library of the model `name`, admitted for the write, or the refusal
/// when it is not mounted (`None`).
pub(crate) fn mounted_for_model<T>(name: &str, library: Option<T>) -> Result<T> {
    let Some(library) = library else {
        bail!(
            "the SPICE model \"{name}\" lives in a library that is not mounted, so the \
             component was not saved"
        );
    };
    Ok(library)
}

#[cfg(test)]
mod tests {
    use signex_library::RowId;

    use super::*;

    fn refusal<T: std::fmt::Debug>(answer: Result<T>) -> String {
        answer.expect_err("refused").to_string()
    }

    #[test]
    fn a_row_another_user_holds_is_not_saved() {
        assert!(refuse_held_row(None).is_ok());
        assert_eq!(
            refusal(refuse_held_row(Some(RowHolder::SinceTheOpen("ada")))),
            "this row is being edited by ada; it is open read-only"
        );
        assert_eq!(
            refusal(refuse_held_row(Some(RowHolder::SinceAnEdit("ada")))),
            "this row's edit lock was lost and ada holds it now; your edits are kept"
        );
    }

    #[test]
    fn a_row_waits_for_the_rename_of_its_own_table_only() {
        let id = RowId::from_uuid(uuid::Uuid::nil());
        let address = EditorAddress::new("/w/lib.snxlib".into(), "Resistors".into(), id);
        assert!(is_table_renaming(&address, Some("Resistors")));
        assert!(!is_table_renaming(&address, Some("Capacitors")));
        assert!(!is_table_renaming(&address, None));
    }

    fn home(root: &str, read_only: Option<&str>) -> Option<ModelHome> {
        Some(ModelHome {
            root: root.into(),
            read_only: read_only.map(|why| anyhow::anyhow!(why.to_string())),
        })
    }

    #[test]
    fn a_model_is_written_where_it_lives() {
        let row_library = Path::new("/w/rows.snxlib");
        let plan = |home| plan_model_write("LM358", row_library, home);
        let same = plan(home("/w/rows.snxlib", None)).expect("goes");
        assert_eq!(same, ModelWritePlan::WithTheRow("/w/rows.snxlib".into()));
        let other = plan(home("/w/models.snxlib", None)).expect("goes");
        let models = PathBuf::from("/w/models.snxlib");
        assert_eq!(other, ModelWritePlan::InItsLibrary(models));
    }

    #[test]
    fn a_row_is_not_saved_without_its_model() {
        let row_library = Path::new("/w/rows.snxlib");
        let plan = |home| refusal(plan_model_write("LM358", row_library, home));
        assert_eq!(
            plan(None),
            "the SPICE model \"LM358\" lives in a library that is not open, so the component \
             was not saved; open that library and save again"
        );
        // Its own library refuses it too, before it is compared with the row's.
        assert_eq!(
            plan(home("/w/rows.snxlib", Some("read-only"))),
            "the SPICE model \"LM358\" cannot be saved (read-only), so the component was not \
             saved"
        );
        assert_eq!(
            refusal(mounted_for_model::<()>("LM358", None)),
            "the SPICE model \"LM358\" lives in a library that is not mounted, so the \
             component was not saved"
        );
        assert_eq!(mounted_for_model("LM358", Some(1)).expect("mounted"), 1);
    }
}
