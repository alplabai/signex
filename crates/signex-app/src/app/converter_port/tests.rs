use super::*;

/// The leave a person gets, over the native ports, with no app.
pub(crate) fn person_access(output: &Path) -> ConverterAccess {
    let (membership, person) = signex_commands::admission::unrestricted();
    let admission = Admission::desktop(membership).0;
    let ports = InstalledPorts::install(crate::configure::native::native_ports());
    ConverterAccess {
        output: output.to_path_buf(),
        grant: grant(
            &admission,
            &Subject::person(person),
            ports.ok().map(Arc::new),
            output,
        ),
    }
}

/// Each output the dialog accepts today is granted, one with `..` too.
#[test]
fn a_person_may_run_a_converter_into_any_full_path() {
    let folder = std::env::temp_dir();
    for output in [folder.join("P"), folder.join("a").join("..").join("P")] {
        let access = person_access(&output);
        assert_eq!(access.grant.err(), None, "{}", output.display());
    }
}

/// An answer that is not a run's end is a failure the import shows.
#[test]
fn an_answer_that_never_comes_is_a_failure() {
    assert!(matches!(ended(None), Err(ConverterFailure::NotStarted(_))));
    assert!(matches!(
        ended(Some(Err("it panicked".into()))),
        Err(ConverterFailure::Lost(why)) if why == "it panicked"
    ));
}
