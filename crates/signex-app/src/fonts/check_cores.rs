//! The "Processor cores for design rule checks" preference (#4138), one
//! `prefs.json` key: a number, or `null` for Automatic.

use super::*;

/// The `prefs.json` key of the preference.
pub const CHECK_CORES_KEY: &str = "check_cores";

/// The cores chosen; `None`, also for a missing or broken value, is Automatic.
pub fn read_check_cores_pref_from(json: Option<&serde_json::Value>) -> Option<usize> {
    let stored = json?.get(CHECK_CORES_KEY)?.as_u64()?;
    usize::try_from(stored).ok().filter(|&cores| cores > 0)
}

/// Persist the preference without clobbering other keys.
pub fn write_check_cores_pref(cores: Option<usize>) {
    write_check_cores_pref_at(&prefs_path(), cores)
}

/// Same as [`write_check_cores_pref`] but writes to `path`.
pub fn write_check_cores_pref_at(path: &Path, cores: Option<usize>) {
    write_pref_value(path, CHECK_CORES_KEY, serde_json::json!(cores))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_broken_value_reads_as_automatic() {
        assert_eq!(read_check_cores_pref_from(None), None);
        for stored in ["{}", r#"{"check_cores": 0}"#, r#"{"check_cores": "6"}"#] {
            let json = serde_json::from_str(stored).expect("json");
            assert_eq!(read_check_cores_pref_from(Some(&json)), None, "{stored}");
        }
    }

    #[test]
    fn the_choice_survives_a_write_and_a_read() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("prefs.json");
        for cores in [Some(6), None] {
            write_check_cores_pref_at(&path, cores);
            let json = read_prefs_json(&path);
            assert_eq!(read_check_cores_pref_from(json.as_ref()), cores);
        }
    }
}
