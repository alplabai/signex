//! #4259: an Export Job's board work states the board's last check, and a
//! run that validated states its own Validate's check instead; a DRC that
//! could not run states not checked.

use signex_types::output_job::{
    CheckedDrc, CheckedRules, DrcCounts, DrcStatus, GerberSettings, OutputKind, PlannedOutput,
    RulesSource, ValidateOutcome,
};
use signex_types::project::BASE_VARIANT;

use super::with_validated_drc;
use crate::app::handlers::last_drc_status;
use crate::app::handlers::menu::export::job_outputs::JobWork;
use crate::app::handlers::pcb_drc_status_tests::{app_with_board, checked, clearance};

fn drc_of(work: &JobWork) -> DrcStatus {
    match work {
        JobWork::Board { job, .. } => job.drc.clone(),
        _ => panic!("a board output makes board work"),
    }
}

#[test]
fn a_validated_run_states_its_own_check_over_the_board_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    crate::app::handlers::menu::export::tests::bind_projects(&mut app);
    checked(&mut app, &path, vec![clearance(1)]);
    let output = PlannedOutput {
        name: "Gerbers".to_string(),
        kind: OutputKind::Gerber,
        file: "board".to_string(),
        dpi: 0,
        odb_folder: false,
        gerber: GerberSettings::default(),
    };
    let work = || {
        app.board_job_work(&path, &output, BASE_VARIANT)
            .expect("work")
    };

    let last = last_drc_status(&app, &path);
    assert!(matches!(last, DrcStatus::Checked(_)), "{last:?}");
    assert_eq!(drc_of(&with_validated_drc(work(), None)), last);

    let mut validated = ValidateOutcome::with_errors(0, Vec::new(), Vec::new());
    validated.drc = Some(CheckedDrc {
        counts: DrcCounts::default(),
        rules: CheckedRules {
            source: RulesSource::BuiltIn,
            digest: "0123456789ab".to_owned(),
        },
    });
    let own = with_validated_drc(work(), Some(&validated));
    assert_eq!(drc_of(&own), validated.drc_status());
    assert_ne!(drc_of(&own), last);

    let failed = ValidateOutcome::default();
    let none = with_validated_drc(work(), Some(&failed));
    assert_eq!(drc_of(&none), DrcStatus::NotChecked);
}
