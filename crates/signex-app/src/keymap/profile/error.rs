use std::{error::Error, fmt, io};

use signex_i18n::{RenderTranslatable, Translatable, ids};

#[derive(Debug)]
pub enum ProfileLoadError {
    Toml(toml::de::Error),
    TomlSerialize(toml::ser::Error),
    Io(io::Error),
    KeyParse(crate::keymap::KeyParseError),
    NoConfigDir,
    InvalidHeader(String),
    UnsupportedHeaderVersion(u32),
    UnsupportedSchemaVersion(u32),
    InvalidProfileId(String),
    DuplicateProfileId,
    UnknownActiveProfile(String),
    BuiltInMutation(String),
    NoActionExport,
    UnknownBindingSlot,
    /// The shortcuts file no longer holds the set the write started from:
    /// another writer changed it since it was read (#3033).
    ChangedOnDisk,
    /// Another writer holds the shortcuts file's lock, and this write was
    /// not to wait for it (#3033).
    WriteBusy,
    /// Another writer held the shortcuts file's lock past `deadline`: a
    /// program that stopped while holding it leaves it held.
    LockTimeout {
        sidecar: std::path::PathBuf,
        deadline: std::time::Duration,
    },
    /// The lock file `sidecar` could not be created, opened or locked.
    LockFile {
        sidecar: std::path::PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for ProfileLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Toml(error) => write!(f, "{error}"),
            Self::TomlSerialize(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::KeyParse(error) => write!(f, "{error}"),
            Self::NoConfigDir => f.write_str("no config directory available"),
            Self::InvalidHeader(error) => write!(f, "invalid shortcut profile header: {error}"),
            Self::UnsupportedHeaderVersion(version) => {
                write!(f, "unsupported Signex settings header version {version}")
            }
            Self::UnsupportedSchemaVersion(version) => {
                write!(f, "unsupported keyboard shortcut schema version {version}")
            }
            Self::InvalidProfileId(id) => write!(f, "invalid shortcut profile id `{id}`"),
            Self::DuplicateProfileId => f.write_str("duplicate shortcut profile id"),
            Self::UnknownActiveProfile(id) => write!(f, "unknown shortcut profile `{id}`"),
            Self::BuiltInMutation(id) => write!(f, "built-in profile `{id}` cannot be modified"),
            Self::NoActionExport => f.write_str("no-action shortcut bindings cannot be exported"),
            Self::UnknownBindingSlot => {
                f.write_str("that shortcut no longer exists in the profile")
            }
            Self::WriteBusy => {
                f.write_str("another program is saving the keyboard shortcuts; try again")
            }
            Self::LockTimeout { sidecar, deadline } => f.write_str(
                &Translatable::new(ids::PREFERENCES_KEYMAP_LOCK_TIMEOUT)
                    .arg("path", sidecar.display().to_string())
                    .arg("seconds", deadline.as_secs().to_string())
                    .render_en_us(),
            ),
            Self::LockFile { sidecar, source } => f.write_str(
                &Translatable::new(ids::PREFERENCES_KEYMAP_LOCK_FILE_FAILED)
                    .arg("path", sidecar.display().to_string())
                    .arg("error", source.to_string())
                    .render_en_us(),
            ),
            Self::ChangedOnDisk => f.write_str(
                "the shortcuts file was changed elsewhere since it was read, so it was left as it is",
            ),
        }
    }
}

impl Error for ProfileLoadError {}
