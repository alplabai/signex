//! `query_rule_profiles` (#3625, decisions of 2026-12-06): the rule profiles
//! a check's `rules=<name>` can name, as the ERC dialog's profile manager
//! lists them (`rule_profiles::list_library`): the shipped profile,
//! `User Default`, then the rest by name, and a sentence for each library
//! file that could not be used. It reads the user's own library (a headless
//! run's read-only carve-out, `rule_profiles::user_profiles_dir`) off the UI
//! thread. See `docs/CLI.md`, "Rule profiles".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::Translatable;
use signex_i18n::ids;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::rule_profiles::{self, ProfileKind, ProfileListing};

impl Signex {
    /// List the profiles; answered once the library is read.
    pub(super) fn query_rule_profiles(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        self.answer_off_thread(command, args, PathBuf::new(), not_listed, || {
            let dir = rule_profiles::user_profiles_dir();
            let listing = rule_profiles::list_library(dir.as_deref());
            Ok(listing_json(&listing, dir.as_deref()))
        })
    }
}

fn not_listed(reason: String) -> Translatable {
    Translatable::new(ids::DIALOG_ERC_PROFILE_CMD_NOT_LISTED).arg("reason", reason)
}

/// The answer: the library folder, each profile and each problem.
fn listing_json(listing: &ProfileListing, dir: Option<&Path>) -> Value {
    let profiles: Vec<Value> = listing
        .profiles
        .iter()
        .map(|listed| {
            json!({
                "name": listed.profile.name,
                "version": listed.profile.version,
                "kind": kind_name(listed.kind),
            })
        })
        .collect();
    json!({
        "folder": dir.map(|dir| dir.display().to_string()),
        "profiles": profiles,
        "problems": listing.problems,
    })
}

fn kind_name(kind: ProfileKind) -> &'static str {
    match kind {
        ProfileKind::Builtin => "built_in",
        ProfileKind::UserDefault => "user_default",
        ProfileKind::User => "user",
    }
}
