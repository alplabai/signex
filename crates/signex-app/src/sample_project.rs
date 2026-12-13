//! The bundled sample project behind Help ▸ Open Sample Project.
//!
//! The design is embedded in the binary and unpacked into the per-user
//! config directory on first use, so the copy the tester opens is
//! writable and survives later launches. A copy that already exists is
//! never overwritten: the tester's edits win.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const PROJECT_FILE: &str = "linear-regulator.snxprj";
const SHEET_FILE: &str = "linear-regulator.snxsch";

const PROJECT_SOURCE: &str = include_str!("../assets/sample-project/linear-regulator.snxprj");
pub(crate) const SHEET_SOURCE: &str =
    include_str!("../assets/sample-project/linear-regulator.snxsch");

/// `<config_dir>/signex/samples/linear-regulator/`, or `None` when the
/// platform offers no config directory.
pub fn sample_root() -> Option<PathBuf> {
    crate::config_root::config_root().map(|root| root.join("samples").join("linear-regulator"))
}

/// The sample's project file inside `root`.
pub fn project_path(root: &Path) -> PathBuf {
    root.join(PROJECT_FILE)
}

/// The sample's schematic sheet inside `root`.
pub fn sheet_path(root: &Path) -> PathBuf {
    root.join(SHEET_FILE)
}

/// Make sure the sample files exist under `root`, writing only the ones
/// that are missing. Returns the `(project, sheet)` paths.
pub fn ensure_extracted(root: &Path) -> Result<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(root)
        .with_context(|| format!("create sample directory {}", root.display()))?;
    let project = project_path(root);
    let sheet = sheet_path(root);
    for (path, source) in [(&project, PROJECT_SOURCE), (&sheet, SHEET_SOURCE)] {
        // Written only where nothing is, a link included, so the tester's
        // copy is never replaced, even one made meanwhile (#3750).
        match crate::io_ports::write_new(path, source.as_bytes(), true) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error).with_context(|| format!("write sample file {}", path.display()));
            }
        }
    }
    Ok((project, sheet))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::format::SnxSchematic;

    #[test]
    fn sample_sheet_round_trips() {
        let first = SnxSchematic::parse(SHEET_SOURCE).expect("sample parses");
        let written = first.write_string().expect("sample serialises");
        // The asset must be exactly what the writer emits: a field dropped
        // on parse would otherwise survive a parse -> write -> parse check.
        assert_eq!(written, SHEET_SOURCE, "asset must be writer-canonical");
        let second = SnxSchematic::parse(&written).expect("rewritten sample parses");
        assert_eq!(written, second.write_string().expect("second serialise"));
    }

    #[test]
    fn sample_sheet_is_self_contained_and_erc_clean() {
        let sheet = SnxSchematic::parse(SHEET_SOURCE)
            .expect("sample parses")
            .sheet;
        for symbol in &sheet.symbols {
            assert!(
                sheet.body_of(symbol).is_some(),
                "{} needs its lib symbol embedded so no library has to be mounted",
                symbol.lib_id
            );
        }
        // Same entry point as F8 (`handle_run_erc`): a one-sheet project graph,
        // the sheet's own resolution submap, then the severity overrides.
        let path = PathBuf::from("linear-regulator.snxsch");
        let sheets = std::collections::HashMap::from([(path.clone(), sheet.clone())]);
        let graph = crate::app::project_sheets::project_graph(&sheets, None, None);
        let key = crate::app::project_sheets::sheet_key(&path, None);
        let violations = signex_erc::apply_overrides(
            signex_erc::run_with_project(&sheet, Some(&key), &graph.resolved, &graph.sheets),
            &std::collections::HashMap::new(),
        );
        assert!(
            violations.is_empty(),
            "sample must be ERC-clean: {violations:?}"
        );
    }

    #[test]
    fn extraction_writes_missing_files_and_keeps_existing_edits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("samples").join("linear-regulator");
        let (project, sheet) = ensure_extracted(&root).expect("first extract");
        assert!(project.exists() && sheet.exists());

        std::fs::write(&sheet, "edited").expect("edit");
        ensure_extracted(&root).expect("second extract");
        assert_eq!(std::fs::read_to_string(&sheet).expect("read"), "edited");
    }

    /// #3750: a link the tester put at a sample's name stays, even when its
    /// target is gone; `try_exists` read it as missing and it was replaced.
    #[cfg(unix)]
    #[test]
    fn extraction_keeps_a_dangling_link_at_a_sample_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("linear-regulator");
        std::fs::create_dir_all(&root).expect("mkdir");
        let sheet = sheet_path(&root);
        std::os::unix::fs::symlink(dir.path().join("moved.snxsch"), &sheet).expect("link");

        ensure_extracted(&root).expect("extract");

        let meta = std::fs::symlink_metadata(&sheet).expect("still there");
        assert!(meta.file_type().is_symlink(), "the link was replaced");
        assert!(
            project_path(&root).is_file(),
            "the missing project is written"
        );
    }

    /// #1798 — no field or net label of the sample touches a part. Text drawn
    /// at its true size crowded the +5V label into its power bar, U1's
    /// reference against pin 3, and J2's value into its body.
    #[test]
    fn sample_text_clears_every_part() {
        use signex_types::schematic::{
            Aabb, field_effective_style, lower_placed_symbol, primitives_bounds, text_aabb,
        };
        crate::fonts::measure::install_hermetic();
        let sheet = SnxSchematic::parse(SHEET_SOURCE)
            .expect("sample parses")
            .sheet;
        let bodies: Vec<(String, Aabb)> = sheet
            .symbols
            .iter()
            .filter_map(|sym| {
                let parts = lower_placed_symbol(
                    sheet.body_of(sym),
                    sym,
                    &signex_types::schematic::SchematicDefaults::BUILT_IN,
                );
                primitives_bounds(&parts).map(|b| (sym.reference.clone(), b))
            })
            .collect();
        let touches = |text: &Aabb| bodies.iter().find(|(_, b)| text.overlaps_interior(b));
        for sym in sheet.symbols.iter().filter(|s| !s.is_power) {
            for (what, content, prop) in [
                ("reference", &sym.reference, &sym.ref_text),
                ("value", &sym.value, &sym.val_text),
            ] {
                let Some(prop) = prop.as_ref().filter(|p| !p.hidden) else {
                    continue;
                };
                let (rotation, h, v) = field_effective_style(prop, sym);
                let text = text_aabb(
                    content,
                    prop.font_size,
                    (prop.position.x, prop.position.y),
                    rotation,
                    h,
                    v,
                    signex_types::font::resolve_family(
                        prop.font_family.as_deref(),
                        sheet.font_family.as_deref(),
                    )
                    .as_deref(),
                );
                assert!(
                    touches(&text).is_none(),
                    "{} {what} {text:?} touches {:?}",
                    sym.reference,
                    touches(&text)
                );
            }
        }
        for label in &sheet.labels {
            let text = text_aabb(
                &label.text,
                label.font_size,
                (label.position.x, label.position.y),
                label.rotation,
                label.justify,
                label.justify_v,
                signex_types::font::resolve_family(
                    label.font_family.as_deref(),
                    sheet.font_family.as_deref(),
                )
                .as_deref(),
            );
            assert!(
                touches(&text).is_none(),
                "label {} {text:?} touches {:?}",
                label.text,
                touches(&text)
            );
        }
    }
}
