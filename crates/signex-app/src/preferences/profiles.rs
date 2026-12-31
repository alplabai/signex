//! Rule Profiles page (#1608, mockup rows 92 and 148): the profile list with
//! its default radios and actions on the left (`list`), the selected
//! profile's rule editor on the right (`editor`). The editor is the one the
//! ERC dialog uses, shown one half at a time. Above them, the live check
//! switch (`live_erc`, mockup row 213).

mod editor;
mod list;
mod live_erc;
mod missing;
mod page_state;
mod rule_list_filter;

pub(crate) use missing::missing_change_words;
pub use page_state::{ProfileEditorTab, ProfileNameAction};
pub use rule_list_filter::RuleListFilter;

use std::sync::Arc;

use super::setting_row::{self, PAGE_PAD, PAGE_PAD_TOP};
use super::*;
use iced::widget::{Widget, column, container, row};
use iced::{Element, Length, Padding};
use signex_i18n::{I18n, ids, t};
use signex_widgets::{raw, text};

use crate::app::core::checks::missing_profile_changes::MissingChanges;
use crate::app::rule_profile_ui::{MachineRulesIssue, ProfileManager};
use crate::kit::inset;
use crate::rule_profiles::{ProfileKind, ProfileListing};

/// The profile column: 300 px at the 12 px body.
const LIST_W: f32 = TS.body * 25.0;
/// The gap between the list and the editor.
const COLUMN_GAP: f32 = TS.body * 4.0 / 3.0;

/// What an action on the profile library did, for the status line and the
/// follow-up work (the default choice must follow a rename or delete).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileAction {
    Created(String),
    Renamed { old: String, new: String },
    Deleted(String),
}

/// Messages of the Rule Profiles pane. Nested under `PrefMsg::Profiles`.
#[derive(Debug, Clone)]
pub enum ProfilesMsg {
    /// The library was read.
    Listed(Arc<ProfileListing>),
    /// A profile was picked in the list.
    Selected(String),
    /// The page's own view state changed.
    Page(ProfilePageMsg),
    /// A severity cell of the editor was clicked.
    SeverityChanged(signex_erc::RuleKind, signex_erc::Severity),
    /// A pin-matrix cell of the editor was clicked.
    PinCellCycled { row: u8, col: u8 },
    /// The editor's "Changed only" chip was switched; carries the new state.
    ChangedOnlyToggled(bool),
    /// The editor's "Filter rules" field changed.
    RuleFilterChanged(String),
    /// The name field changed.
    NameInputChanged(String),
    /// The default profile for new projects was chosen; `None` is automatic.
    DefaultChosen(Option<String>),
    /// New profile from the shipped rules, named by the name field.
    CreateRequested,
    /// Copy of the selected profile, named by the name field.
    DuplicateRequested,
    /// Rename the selected profile to the name field.
    RenameRequested,
    /// Ask before putting the selected profile's rules back to the shipped
    /// ones.
    ResetRequested,
    /// The user confirmed the reset.
    ResetConfirmed,
    /// The user backed out of the reset.
    ResetCancelled,
    /// Ask before deleting the selected profile.
    DeleteRequested,
    /// The user confirmed the delete.
    DeleteConfirmed,
    /// The user backed out of the delete.
    DeleteCancelled,
    /// Apply again was pressed on a change its profile's file lacks, by the
    /// failed write's seq (#4220).
    MissingChangeApplyAgainRequested(u64),
    /// The person confirmed Apply again over a newer saved change.
    MissingChangeApplyAgainConfirmed,
    /// The person backed out of that Apply again.
    MissingChangeApplyAgainCancelled,
    /// Drop was pressed on a change its profile's file lacks, by the failed
    /// write's seq (#4220).
    MissingChangeDropRequested(u64),
    /// A create / duplicate / rename / delete ended.
    ActionFinished(Arc<Result<ProfileAction, String>>),
    /// "Check nets as you edit" was switched (#3142); carries the new state.
    /// Saved at once, as `toggle_live_erc` does.
    LiveErcToggled(bool),
}

/// The page's view state: the editor tab, the one open rule, the name field.
#[derive(Debug, Clone)]
pub enum ProfilePageMsg {
    /// Severity per rule or Pin Connection Matrix was picked.
    EditorTabPicked(ProfileEditorTab),
    /// A rule's name was clicked: the editor shows that rule alone.
    RuleOpened(signex_erc::RuleKind),
    /// The one-rule editor was closed.
    RuleClosed,
    /// New, Duplicate or Rename was pressed: the name field opens for it.
    NamePromptOpened(ProfileNameAction),
    /// The name field's Cancel was pressed.
    NamePromptCancelled,
    /// The name field was confirmed: its action runs.
    NamePromptConfirmed,
}

fn pane(msg: ProfilesMsg) -> PrefMsg {
    PrefMsg::Profiles(msg)
}

fn page(msg: ProfilePageMsg) -> PrefMsg {
    pane(ProfilesMsg::Page(msg))
}

/// What the page shows beside the manager: where the profiles' writes stand,
/// and the live text size.
#[derive(Debug, Clone, Copy)]
pub struct ProfilesPage<'a> {
    /// A profile edit is still on its way to its file.
    pub saving: bool,
    /// The failed edits the files still lack (#4220).
    pub missing: &'a MissingChanges,
    pub scale: crate::styles::TextScale,
}

pub(super) fn content_profiles<'a>(
    manager: &'a ProfileManager,
    shown: ProfilesPage<'a>,
    machine_issue: Option<MachineRulesIssue<'a>>,
    default_profile: Option<&'a str>,
    live_erc: bool,
    tokens: &'a signex_types::theme::ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    // The page padding of every Preferences page (the mockup's 18 / 24).
    let side = PAGE_PAD;
    let header = container(setting_row::page_heading(
        t!(i18n, ids::PREFERENCES_PROFILES_TITLE),
        t!(i18n, ids::PREFERENCES_PROFILES_HELP),
        tokens,
    ))
    .padding(Padding {
        top: PAGE_PAD_TOP,
        left: side,
        right: side,
        ..Padding::ZERO
    });

    // The live check row sits above the profiles (mockup row 213) and does
    // not wait for the library to be read.
    let body = column![header, live_erc::view(live_erc, tokens, i18n)];
    if !manager.loaded {
        return body
            .push(
                container(
                    text(t!(i18n, ids::PREFERENCES_PROFILES_READING))
                        .size(TS.body)
                        .style(text_muted),
                )
                .padding(inset::horizontal(side))
                .boxed(),
            )
            .boxed();
    }

    let mut left = list::view(manager, default_profile, tokens, i18n);
    for problem in &manager.listing.problems {
        left = left.push(
            // raw: the library reader words its problems, in English (#2061).
            text(raw(problem.clone()))
                .size(TS.caption)
                .style(text_warning)
                .boxed(),
        );
    }
    if let Some((is_error, message)) = &manager.status {
        // raw: the action result is set by its handler (#2061: handler-worded state text).
        let styled = text(raw(message.clone())).size(TS.caption);
        left = left.push(if *is_error {
            styled.style(text_warning).boxed()
        } else {
            styled.style(text_muted).boxed()
        });
    }

    let selected = manager.selected_profile();
    // Lookup key of the missing-changes list, folded as it stores them; not UI text.
    // ast-grep-ignore: no-case-in-view
    let missing_key = selected.map(|l| l.profile.name.to_lowercase());
    if let Some(key) = missing_key.as_deref()
        && shown.missing.has(key)
    {
        let list = missing::MissingList {
            missing: shown.missing,
            confirming: manager.confirm_apply_again,
            scale: shown.scale,
        };
        left = left.push(missing::view(list, key, tokens, i18n));
    }
    let notice = selected
        .filter(|l| l.kind == ProfileKind::UserDefault)
        .and(machine_issue);
    // "Saved" is claimed only when no edit is on its way and this profile's
    // shown rules are the ones in its file, with no change of it missing.
    let is_saved = !shown.saving
        && !manager.busy
        && notice.is_none()
        && !selected.is_some_and(|l| manager.write_failed(&l.profile.name))
        && !missing_key.is_some_and(|key| shown.missing.has(&key));
    let notice = notice.map(|issue| issue.localized(i18n));
    let right: Element<'a, PrefMsg> = match selected {
        Some(listed) => editor::view(manager, listed, is_saved, notice, tokens, i18n),
        None => text(t!(i18n, ids::PREFERENCES_PROFILES_NONE_SELECTED))
            .size(TS.body)
            .style(text_muted)
            .boxed(),
    };
    body.push(
        row![
            container(left).width(LIST_W),
            container(right).width(Length::Fill),
        ]
        .spacing(COLUMN_GAP)
        .padding(Padding {
            left: side,
            right: side,
            bottom: PAGE_PAD,
            ..Padding::ZERO
        })
        .boxed(),
    )
    .boxed()
}

/// The texts of the Rule Profiles page as `app` shows it now, laid out, with
/// the isolation marks the page's arguments carry taken out.
#[cfg(test)]
pub(crate) fn page_texts(app: &crate::app::Signex) -> Vec<String> {
    let element = content_profiles(
        &app.ui_state.profile_manager,
        ProfilesPage {
            saving: !app.document_state.profile_writes_idle(),
            missing: app.document_state.missing_profile_changes(),
            scale: app.ui_state.text_scale,
        },
        app.machine_rules_issue(),
        None,
        app.ui_state.live_erc.enabled,
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
    );
    crate::layout_probe::lay_out_texts(element, iced::Size::new(1000.0, 900.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[cfg(test)]
mod tests {
    use signex_i18n::{Arg, I18n, LanguagePref, ids};

    fn row(i18n: &I18n) -> String {
        i18n.message_plain(
            ids::PREFERENCES_PROFILES_ROW,
            &[
                ("name", Arg::from("Signex Default")),
                ("version", Arg::from("1.2")),
            ],
        )
    }

    /// #2058: a profile row keeps its English and follows the language.
    #[test]
    fn a_profile_row_keeps_its_english_and_follows_the_language() {
        assert_eq!(row(&I18n::en_us()), "Signex Default  v1.2");
        let xa = I18n::new(&LanguagePref::Locale("en-XA".to_owned()));
        assert_ne!(row(&xa), row(&I18n::en_us()));
        assert_ne!(
            xa.message_plain(ids::PREFERENCES_PROFILES_TITLE, &[]),
            "Rule Profiles"
        );
    }

    mod saved_pill {
        use std::sync::Arc;

        use signex_erc::{RuleKind, Severity};
        use signex_types::project::ErcRules;

        use crate::app::{ErcMsg, Message, PreferencesMsg, Signex};
        use crate::preferences::{PrefMsg, ProfileAction, ProfilesMsg};
        use crate::rule_profiles::{self, USER_DEFAULT_PROFILE_NAME};

        fn send(app: &mut Signex, msg: ProfilesMsg) {
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
                PrefMsg::Profiles(msg),
            )));
        }

        fn write_failed(app: &mut Signex) {
            let _ = app.update(Message::Erc(ErcMsg::ProfileWriteFinished(Arc::new(Err(
                "disk full.".to_string(),
            )))));
        }

        fn relist(app: &mut Signex, lib: &std::path::Path) {
            let listing = rule_profiles::list_library(Some(lib));
            send(app, ProfilesMsg::Listed(Arc::new(listing)));
        }

        fn page(app: &Signex) -> Vec<String> {
            super::super::page_texts(app)
        }

        fn shows_saved(app: &Signex) -> bool {
            page(app).iter().any(|t| t == "Saved")
        }

        fn app_with_library(lib: &std::path::Path) -> Signex {
            rule_profiles::write_user_default(lib, ErcRules::default()).unwrap();
            rule_profiles::save_named_profile(lib, "Company", "1.0", ErcRules::default(), false)
                .unwrap();
            let (mut app, _) = Signex::new();
            app.document_state.machine_rules.severity.clear();
            app.document_state.machine_rules.pin_matrix.clear();
            relist(&mut app, lib);
            app
        }

        /// #2765: after a failed write of the machine's rules the page does
        /// not claim Saved, says why, and shows the rule ERC runs with.
        #[test]
        fn a_failed_machine_write_is_not_saved_and_the_page_agrees_with_erc() {
            let lib = tempfile::tempdir().unwrap();
            let mut app = app_with_library(lib.path());
            send(
                &mut app,
                ProfilesMsg::Selected(USER_DEFAULT_PROFILE_NAME.into()),
            );
            assert!(shows_saved(&app));

            send(
                &mut app,
                ProfilesMsg::SeverityChanged(RuleKind::UnusedPin, Severity::Off),
            );
            write_failed(&mut app);
            relist(&mut app, lib.path());

            let texts = page(&app);
            assert!(!texts.iter().any(|t| t == "Saved"), "{texts:#?}");
            assert!(
                texts
                    .iter()
                    .any(|t| t.contains("not saving") && t.contains("disk full")),
                "{texts:#?}"
            );
            let listed = app.ui_state.profile_manager.selected_profile().unwrap();
            let shown = signex_erc::project_rules::resolve(&listed.profile.erc).severity;
            assert_eq!(shown.get(&RuleKind::UnusedPin), Some(&Severity::Off));
            assert_eq!(
                shown.get(&RuleKind::UnusedPin),
                app.document_state
                    .machine_rules
                    .severity
                    .get(&RuleKind::UnusedPin),
            );
        }

        /// #2765: a refused name says nothing about any file, and a failed
        /// write hides Saved on its own profile only, until the files are read.
        #[test]
        fn an_old_error_hides_saved_only_on_the_profile_it_belongs_to() {
            let lib = tempfile::tempdir().unwrap();
            let mut app = app_with_library(lib.path());
            send(&mut app, ProfilesMsg::Selected("Company".into()));
            let refused: Result<ProfileAction, String> = Err("That name is taken.".into());
            send(&mut app, ProfilesMsg::ActionFinished(Arc::new(refused)));
            assert!(shows_saved(&app), "a refused name hid Saved");

            send(
                &mut app,
                ProfilesMsg::SeverityChanged(RuleKind::UnusedPin, Severity::Off),
            );
            write_failed(&mut app);
            assert!(!shows_saved(&app), "the failed profile still claims Saved");
            send(
                &mut app,
                ProfilesMsg::Selected(USER_DEFAULT_PROFILE_NAME.into()),
            );
            assert!(shows_saved(&app), "another profile lost Saved");

            // #4220: reading the files again does not clear the failed edit;
            // it stays listed, so Saved stays hidden until it is dropped.
            send(&mut app, ProfilesMsg::Selected("Company".into()));
            relist(&mut app, lib.path());
            assert!(!shows_saved(&app), "the failed edit is still listed");
            let failed = (app.document_state.missing_profile_changes().of("company"))
                .map(|change| change.seq)
                .collect::<Vec<_>>();
            assert_eq!(failed.len(), 1, "setup: the failed edit is listed");
            send(&mut app, ProfilesMsg::MissingChangeDropRequested(failed[0]));
            assert!(
                shows_saved(&app),
                "dropped, the page shows what the file holds"
            );
        }

        /// #4220: a missing change of the selected profile is named in words
        /// and hides Saved, on that profile only; dropped, Saved is back.
        #[test]
        fn a_missing_change_is_named_and_hides_saved_until_it_is_dropped() {
            use crate::app::core::checks::missing_profile_changes::MissingChange;
            use crate::rule_profiles::RuleEdit;

            let lib = tempfile::tempdir().unwrap();
            let mut app = app_with_library(lib.path());
            send(&mut app, ProfilesMsg::Selected("Company".into()));
            let missing = app.document_state.missing_profile_changes_mut();
            missing.failed(MissingChange {
                key: "company".into(),
                name: "Company".into(),
                seq: 7,
                edit: RuleEdit::PinCell(0, 1, Severity::Off),
                why: "disk full".into(),
                overtaken: false,
            });
            missing.failed(MissingChange {
                key: "company".into(),
                name: "Company".into(),
                seq: 8,
                edit: RuleEdit::Severity(RuleKind::UnusedPin, Severity::Warning),
                why: "disk full".into(),
                overtaken: true,
            });

            let texts = page(&app);
            assert!(!texts.iter().any(|t| t == "Saved"), "{texts:#?}");
            let pin = |i: usize| signex_erc::pin_matrix::PinAxis::ALL[i].label();
            let cell_line = format!("Pin matrix cell {}/{}: Off was not saved", pin(0), pin(1));
            let rule_line = format!("{}: Warning was not saved", RuleKind::UnusedPin.label());
            let at = |line: &str| texts.iter().position(|t| t == line);
            assert!(
                at(&cell_line).is_some() && at(&rule_line).is_some(),
                "{texts:#?}"
            );
            assert!(at(&cell_line) < at(&rule_line), "in the order made");
            let note = "A newer change of the same rules was saved after it.";
            assert_eq!(
                texts.iter().filter(|t| *t == note).count(),
                1,
                "only the overtaken change says so: {texts:#?}"
            );
            assert!(at(note) > at(&rule_line), "under its change");
            send(
                &mut app,
                ProfilesMsg::Selected(USER_DEFAULT_PROFILE_NAME.into()),
            );
            assert!(shows_saved(&app), "another profile lost Saved");

            send(&mut app, ProfilesMsg::Selected("Company".into()));
            send(&mut app, ProfilesMsg::MissingChangeDropRequested(7));
            send(&mut app, ProfilesMsg::MissingChangeDropRequested(8));
            assert!(shows_saved(&app), "both dropped");
        }
    }
}
