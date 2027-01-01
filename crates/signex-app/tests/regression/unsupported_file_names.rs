//! The development-time file names `.standard_sch`, `.standard_pcb` and
//! `.standard_pro` are file types Signex does not open: the open is refused
//! with the reason, and the file stays as it is.

use std::fs;
use std::path::Path;

use signex_app::app::{CaseProbeOutcome, FileMsg, Message, Signex};
use signex_i18n::RenderTranslatable;
use tempfile::TempDir;

fn sheet_text() -> String {
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    };
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("serialise sheet")
}

fn open(file: &Path) -> Signex {
    let (mut app, _boot) = Signex::new();
    let probed = FileMsg::DirCaseProbed {
        dir: file.parent().expect("a folder").to_path_buf(),
        answer: CaseProbeOutcome::Decided(false),
    };
    let _ = app.update(Message::File(probed));
    let opened = FileMsg::Opened(Some(file.to_path_buf()));
    crate::settle_support::settle(&mut app, Message::File(opened));
    app
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("the folder");
    entries
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

/// The file holds a whole sheet, so only its name can be the reason.
#[test]
fn a_development_time_file_name_is_refused_at_open_and_the_file_stays() {
    for name in [
        "Power.standard_sch",
        "POWER.STANDARD_SCH",
        "Power.standard_pcb",
        "Power.standard_pro",
    ] {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join(name);
        let text = sheet_text();
        fs::write(&file, &text).expect("the file");

        let app = open(&file);

        let notice = app.document_view.error_notice.as_ref();
        let notice = notice.expect("the refusal shows");
        assert_eq!(notice.title.render_en_us(), "Open Failed", "{name}");
        let why = notice.detail.render_en_us();
        let (_, extension) = name.split_once('.').expect("an extension");
        let refused = format!("unsupported file type: .{extension}; Signex opens");
        assert!(why.contains(&refused), "{name}: {why}");
        for opened in [".snxprj", ".snxsch", ".snxpcb"] {
            assert!(why.contains(opened), "{name}: {why}");
        }
        assert!(app.document_state.projects.is_empty(), "{name}");
        assert!(app.document_state.tabs.is_empty(), "{name}");
        assert!(app.document_state.engines.is_empty(), "{name}");
        assert_eq!(fs::read_to_string(&file).expect("the file"), text, "{name}");
        assert_eq!(names_in(dir.path()), [name]);
    }
}
