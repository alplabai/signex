use crate::command::catalog::{
    CatalogTextExt, CommandGroup, all_command_ids, fallback_label, metadata_for,
};
use crate::keymap::ExtensionCommandNames;
use crate::keymap::{
    AppCommandId, BindingConflict, CompiledKeymap, Platform, ProfileLoadError, ShortcutBinding,
    ShortcutBindingAction, ShortcutContext, ShortcutProfile, ShortcutProfileKind,
    ShortcutProfileSet, ShortcutTrigger,
};
use std::collections::{BTreeMap, BTreeSet};

/// The category of a binding to an extension command no installed
/// extension adds.
const EXTENSION_CATEGORY: &str = "extensions";

/// Identity of one trigger row: its position in the active profile's
/// bindings, and in that binding's trigger list (#1378).
///
/// Several rows can share a command and context (`place_wire` is bound to
/// both `P W` and `Ctrl+W`), so neither names the row on its own. Edits
/// replace a trigger in place and never reorder, so a slot stays valid for
/// as long as the active profile does; drafts are dropped on any profile
/// switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingSlot {
    pub binding: usize,
    pub trigger: usize,
}

type TriggerEditKey = BindingSlot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeymapEditorModel {
    profiles: ShortcutProfileSet,
    trigger_drafts: BTreeMap<TriggerEditKey, String>,
    invalid_trigger_drafts: BTreeSet<TriggerEditKey>,
    /// The OS the rows are shown and compiled for; the running OS unless a
    /// test pins another.
    platform: Platform,
}

impl KeymapEditorModel {
    pub fn new(profiles: ShortcutProfileSet) -> Self {
        Self {
            profiles,
            trigger_drafts: BTreeMap::new(),
            invalid_trigger_drafts: BTreeSet::new(),
            platform: Platform::current(),
        }
    }

    /// The same model shown and compiled for `platform`.
    pub fn with_platform(self, platform: Platform) -> Self {
        Self { platform, ..self }
    }

    pub fn built_ins() -> Result<Self, ProfileLoadError> {
        Ok(Self::new(ShortcutProfileSet::built_ins()?))
    }

    pub fn profiles(&self) -> Vec<KeymapEditorProfile> {
        self.profiles
            .profiles()
            .map(|profile| KeymapEditorProfile {
                id: profile.id.clone(),
                name: profile.name.clone(),
                kind: profile.kind,
                binding_count: profile.bindings.len(),
                active: profile.id == self.profiles.active_profile().id,
            })
            .collect()
    }

    /// [`Self::rows_in`] under en-US.
    #[cfg(test)]
    pub fn rows(&self) -> Vec<KeymapEditorRow> {
        self.rows_in(signex_i18n::I18n::en_us_ref())
    }

    /// The rows, labelled in the message language of `i18n`. An extension
    /// command reads as unavailable; see [`Self::rows_in_with`].
    pub fn rows_in(&self, i18n: &signex_i18n::I18n) -> Vec<KeymapEditorRow> {
        self.rows_in_with(i18n, &ExtensionCommandNames::default())
    }

    /// [`Self::rows_in`] with the installed extensions' commands named by
    /// `extensions` ("<extension>: <label>", in their own category). A
    /// binding to an extension command none of them adds stays a row,
    /// labelled unavailable (`docs/DECISIONS.md`, 2026-11-25).
    pub fn rows_in_with(
        &self,
        i18n: &signex_i18n::I18n,
        extensions: &ExtensionCommandNames,
    ) -> Vec<KeymapEditorRow> {
        let active = self.profiles.active_profile();
        let source = match active.kind {
            ShortcutProfileKind::BuiltIn => KeymapEditorSource::BuiltIn(active.id.clone()),
            ShortcutProfileKind::Custom => KeymapEditorSource::Custom(active.id.clone()),
        };

        active
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, binding)| binding.applies_on(self.platform))
            .flat_map(|(binding_index, binding)| {
                let source = source.clone();
                binding
                    .triggers
                    .iter()
                    .enumerate()
                    .filter(move |(_, trigger)| {
                        !unbind_only_cancels_a_row(active, binding_index, trigger, self.platform)
                    })
                    .map(move |(trigger_index, trigger)| {
                        let command = binding.action.command().cloned();
                        let metadata = command.as_ref().and_then(metadata_for);
                        let slot = BindingSlot {
                            binding: binding_index,
                            trigger: trigger_index,
                        };
                        let draft = self.trigger_drafts.get(&slot);
                        let trigger_text = draft
                            .cloned()
                            .unwrap_or_else(|| trigger.display_text_in(self.platform, i18n));
                        let trigger_english = draft
                            .cloned()
                            .unwrap_or_else(|| trigger.display_text_for(self.platform));
                        let trigger_valid = !self.invalid_trigger_drafts.contains(&slot);
                        // What a re-record starts from: the binding's own
                        // spelling, never the display text (on macOS that
                        // has symbols and cannot say `Cmd` from `Mod`).
                        let trigger_config = match self.trigger_drafts.get(&slot) {
                            Some(draft) if !trigger_valid => draft.clone(),
                            _ => trigger.config_text(),
                        };
                        let extension_label = command
                            .as_ref()
                            .and_then(|command| extensions.label_in(i18n, command));
                        let extension_category = command
                            .as_ref()
                            .filter(|command| command.is_extension())
                            .map(|command| {
                                extensions
                                    .get(command)
                                    .map_or(EXTENSION_CATEGORY, |name| name.category)
                                    .to_string()
                            });
                        KeymapEditorRow {
                            slot,
                            command,
                            group: metadata
                                .map(|metadata| metadata.group)
                                .unwrap_or(CommandGroup::General),
                            category: metadata
                                .map(|metadata| metadata.category.to_string())
                                .or(extension_category)
                                .unwrap_or_else(|| "uncategorized".to_string()),
                            label: metadata
                                .map(|metadata| metadata.label_in(i18n))
                                .or(extension_label)
                                .or_else(|| binding.action.command().map(fallback_label))
                                .unwrap_or_else(|| "No action".to_string()),
                            context: binding.context,
                            trigger: trigger_text,
                            trigger_english,
                            trigger_config,
                            trigger_valid,
                            keyboard_editable: matches!(trigger, ShortcutTrigger::KeySequence(_)),
                            unbound: is_unbind_binding(binding)
                                || is_shadowed_by_unbind(
                                    active,
                                    binding_index,
                                    trigger,
                                    self.platform,
                                ),
                            unassigned: false,
                            source: source.clone(),
                        }
                    })
            })
            .collect()
    }

    /// [`Self::rows`] filtered by a case-insensitive search query against
    /// each row's label, command id or trigger text. An empty query
    /// returns every row.
    pub fn filtered_rows_in(&self, i18n: &signex_i18n::I18n, query: &str) -> Vec<KeymapEditorRow> {
        self.filtered_rows_in_with(i18n, &ExtensionCommandNames::default(), query)
    }

    /// [`Self::filtered_rows_in`] with the installed extensions' commands
    /// named, as [`Self::rows_in_with`] names them.
    pub fn filtered_rows_in_with(
        &self,
        i18n: &signex_i18n::I18n,
        extensions: &ExtensionCommandNames,
        query: &str,
    ) -> Vec<KeymapEditorRow> {
        self.rows_in_with(i18n, extensions)
            .into_iter()
            .filter(|row| row.matches_query_in(i18n, query))
            .collect()
    }

    /// [`Self::filtered_rows_in`] under en-US.
    #[cfg(test)]
    pub fn filtered_rows(&self, query: &str) -> Vec<KeymapEditorRow> {
        self.filtered_rows_in(signex_i18n::I18n::en_us_ref(), query)
    }

    /// One row for each command with no key in the active profile on this
    /// OS, so any command can be given one (mockup row 145): the catalog
    /// commands `offers` accepts and every installed extension command.
    /// Each row is Unbound, in the command's own context, and carries the
    /// slot a new binding takes; [`Self::assign_active_trigger`] adds it.
    pub fn unassigned_rows_in_with(
        &self,
        i18n: &signex_i18n::I18n,
        extensions: &ExtensionCommandNames,
        offers: impl Fn(&AppCommandId) -> bool,
    ) -> Vec<KeymapEditorRow> {
        let active = self.profiles.active_profile();
        let bound: BTreeSet<&AppCommandId> = active
            .bindings
            .iter()
            .filter(|binding| binding.applies_on(self.platform))
            .filter_map(|binding| match &binding.action {
                ShortcutBindingAction::Command(command) => Some(command),
                ShortcutBindingAction::Unbind(_) | ShortcutBindingAction::NoAction => None,
            })
            .collect();
        let source = match active.kind {
            ShortcutProfileKind::BuiltIn => KeymapEditorSource::BuiltIn(active.id.clone()),
            ShortcutProfileKind::Custom => KeymapEditorSource::Custom(active.id.clone()),
        };
        let next = BindingSlot {
            binding: active.bindings.len(),
            trigger: 0,
        };
        let catalog = all_command_ids()
            .filter_map(|id| AppCommandId::new(id).ok())
            .filter(|command| offers(command));
        catalog
            .chain(extensions.ids().cloned())
            .filter(|command| !bound.contains(command))
            .map(|command| {
                let metadata = metadata_for(&command);
                let extension = extensions.get(&command);
                KeymapEditorRow {
                    slot: next,
                    group: metadata.map_or(CommandGroup::General, |metadata| metadata.group),
                    category: metadata
                        .map(|metadata| metadata.category)
                        .or(extension.map(|name| name.category))
                        .unwrap_or(EXTENSION_CATEGORY)
                        .to_string(),
                    label: metadata
                        .map(|metadata| metadata.label_in(i18n))
                        .or_else(|| extensions.label_in(i18n, &command))
                        .unwrap_or_else(|| fallback_label(&command)),
                    context: default_context(&command),
                    trigger: String::new(),
                    trigger_english: String::new(),
                    trigger_config: String::new(),
                    trigger_valid: true,
                    keyboard_editable: true,
                    unbound: false,
                    unassigned: true,
                    source: source.clone(),
                    command: Some(command),
                }
            })
            .collect()
    }

    pub fn create_custom_from_active(
        &mut self,
        id: impl Into<String>,
        name: impl Into<String>,
    ) -> Result<(), ProfileLoadError> {
        let profile = self.profiles.active_profile().copy_as_custom(id, name)?;
        let id = profile.id.clone();
        self.profiles.insert_custom_profile(profile)?;
        self.profiles.set_active_profile(id)?;
        self.clear_trigger_drafts();
        Ok(())
    }

    pub fn delete_custom_profile(&mut self, id: &str) -> Result<(), ProfileLoadError> {
        self.profiles.delete_custom_profile(id)?;
        self.clear_trigger_drafts();
        Ok(())
    }

    pub fn set_active_profile(&mut self, id: impl Into<String>) -> Result<(), ProfileLoadError> {
        self.profiles.set_active_profile(id)?;
        self.clear_trigger_drafts();
        Ok(())
    }

    pub fn insert_custom_profile(
        &mut self,
        profile: ShortcutProfile,
    ) -> Result<(), ProfileLoadError> {
        self.profiles.insert_custom_profile(profile)?;
        self.clear_trigger_drafts();
        Ok(())
    }

    pub fn active_profile(&self) -> &ShortcutProfile {
        self.profiles.active_profile()
    }

    pub fn profile_set(&self) -> &ShortcutProfileSet {
        &self.profiles
    }

    pub fn active_keymap(&self) -> CompiledKeymap {
        CompiledKeymap::compile_for(self.profiles.active_profile(), self.platform)
    }

    pub fn active_profile_is_custom(&self) -> bool {
        self.profiles.active_profile().kind == ShortcutProfileKind::Custom
    }

    pub fn edit_active_trigger(
        &mut self,
        slot: BindingSlot,
        trigger_text: String,
    ) -> Result<(), ProfileLoadError> {
        let key = slot;
        self.trigger_drafts.insert(key, trigger_text.clone());

        if !self.active_profile_is_custom() {
            self.invalid_trigger_drafts.insert(key);
            return Err(ProfileLoadError::BuiltInMutation(
                self.profiles.active_profile().id.clone(),
            ));
        }

        let trigger = match ShortcutTrigger::parse(&trigger_text) {
            Ok(trigger) => trigger,
            Err(error) => {
                self.invalid_trigger_drafts.insert(key);
                return Err(ProfileLoadError::KeyParse(error));
            }
        };

        self.apply_active_trigger(slot, trigger)?;
        self.invalid_trigger_drafts.remove(&key);
        Ok(())
    }

    /// Replace a trigger with an already-parsed one (the recorder's strokes),
    /// so nothing is re-read from display text. The row shows it as this OS
    /// writes it.
    pub fn edit_active_trigger_parsed(
        &mut self,
        slot: BindingSlot,
        trigger: ShortcutTrigger,
    ) -> Result<(), ProfileLoadError> {
        self.trigger_drafts
            .insert(slot, trigger.display_text_for(self.platform));
        if !self.active_profile_is_custom() {
            self.invalid_trigger_drafts.insert(slot);
            return Err(ProfileLoadError::BuiltInMutation(
                self.profiles.active_profile().id.clone(),
            ));
        }
        self.apply_active_trigger(slot, trigger)?;
        // Applied: the row renders the trigger itself, in the language in force.
        self.trigger_drafts.remove(&slot);
        self.invalid_trigger_drafts.remove(&slot);
        Ok(())
    }

    /// Give `command` the key `trigger` in `context` in the active custom
    /// profile, as a new binding after the others so no row's slot moves.
    /// Returns the new binding's slot. A built-in profile is read-only:
    /// editing one means copying it first (Create).
    pub fn assign_active_trigger(
        &mut self,
        command: AppCommandId,
        context: ShortcutContext,
        trigger: ShortcutTrigger,
    ) -> Result<BindingSlot, ProfileLoadError> {
        self.refuse_built_in()?;
        let profile = self.profiles.active_profile_mut();
        profile.bindings.push(ShortcutBinding {
            action: ShortcutBindingAction::Command(command),
            context,
            triggers: vec![trigger],
            platform: None,
        });
        Ok(BindingSlot {
            binding: profile.bindings.len() - 1,
            trigger: 0,
        })
    }

    /// Take the key at `slot` away from its command in the active custom
    /// profile; a binding left with no trigger goes too. Drafts of the
    /// rows after it move with their triggers.
    pub fn remove_active_trigger(&mut self, slot: BindingSlot) -> Result<(), ProfileLoadError> {
        self.refuse_built_in()?;
        let profile = self.profiles.active_profile_mut();
        let binding = profile
            .bindings
            .get_mut(slot.binding)
            .filter(|binding| slot.trigger < binding.triggers.len())
            .ok_or(ProfileLoadError::UnknownBindingSlot)?;
        binding.triggers.remove(slot.trigger);
        let binding_gone = binding.triggers.is_empty();
        if binding_gone {
            profile.bindings.remove(slot.binding);
        }
        self.shift_drafts_after_removal(slot, binding_gone);
        Ok(())
    }

    /// Take every key from `command` in the active custom profile on this
    /// OS; its pointer gestures stay. Returns how many keys went. Pending
    /// drafts are dropped, as on a profile switch.
    pub fn clear_active_command_keys(
        &mut self,
        command: &AppCommandId,
    ) -> Result<usize, ProfileLoadError> {
        self.clear_command_keys_where(command, |_| true)
    }

    /// Take the key `keys` from `command` in the active custom profile on
    /// this OS, compared as the strokes it presses here (`Mod+K` is
    /// `Ctrl+K` off macOS). Returns how many keys went (0 when it had none).
    pub fn clear_active_command_key(
        &mut self,
        command: &AppCommandId,
        keys: &ShortcutTrigger,
    ) -> Result<usize, ProfileLoadError> {
        let platform = self.platform;
        let wanted = resolved_strokes(keys, platform);
        self.clear_command_keys_where(command, |trigger| {
            resolved_strokes(trigger, platform) == wanted
        })
    }

    fn clear_command_keys_where(
        &mut self,
        command: &AppCommandId,
        hit: impl Fn(&ShortcutTrigger) -> bool,
    ) -> Result<usize, ProfileLoadError> {
        self.refuse_built_in()?;
        let platform = self.platform;
        let mut removed = 0;
        self.profiles
            .active_profile_mut()
            .bindings
            .retain_mut(|binding| {
                let ours = binding.applies_on(platform)
                    && matches!(&binding.action, ShortcutBindingAction::Command(c) if c == command);
                if !ours {
                    return true;
                }
                let before = binding.triggers.len();
                binding.triggers.retain(|trigger| {
                    !(matches!(trigger, ShortcutTrigger::KeySequence(_)) && hit(trigger))
                });
                removed += before - binding.triggers.len();
                !binding.triggers.is_empty()
            });
        self.clear_trigger_drafts();
        Ok(removed)
    }

    fn refuse_built_in(&self) -> Result<(), ProfileLoadError> {
        if self.active_profile_is_custom() {
            Ok(())
        } else {
            Err(ProfileLoadError::BuiltInMutation(
                self.profiles.active_profile().id.clone(),
            ))
        }
    }

    /// Re-key the drafts after the trigger at `removed` went (and its
    /// binding, when `binding_gone`); the removed row's own draft is dropped.
    fn shift_drafts_after_removal(&mut self, removed: BindingSlot, binding_gone: bool) {
        let moved = |key: BindingSlot| -> Option<BindingSlot> {
            if key == removed {
                None
            } else if binding_gone && key.binding > removed.binding {
                Some(BindingSlot {
                    binding: key.binding - 1,
                    ..key
                })
            } else if key.binding == removed.binding && key.trigger > removed.trigger {
                Some(BindingSlot {
                    trigger: key.trigger - 1,
                    ..key
                })
            } else {
                Some(key)
            }
        };
        self.trigger_drafts = std::mem::take(&mut self.trigger_drafts)
            .into_iter()
            .filter_map(|(key, draft)| moved(key).map(|key| (key, draft)))
            .collect();
        self.invalid_trigger_drafts = std::mem::take(&mut self.invalid_trigger_drafts)
            .into_iter()
            .filter_map(moved)
            .collect();
    }

    pub fn has_invalid_trigger_drafts(&self) -> bool {
        !self.invalid_trigger_drafts.is_empty()
    }

    /// True when this working copy has diverged from the live profile set —
    /// feeds the Preferences dirty comparator. Valid trigger edits are
    /// applied straight into `profiles` (so the set comparison sees them,
    /// including an edit retyped back to the original, which compares
    /// clean); an *invalid* draft counts as dirty on its own because it is
    /// pending user input that Save refuses to commit.
    pub fn differs_from(&self, live: &ShortcutProfileSet) -> bool {
        self.profiles != *live || !self.invalid_trigger_drafts.is_empty()
    }

    pub fn active_conflicts(&self) -> Vec<BindingConflict> {
        self.active_keymap().conflicts()
    }

    /// Whether any row holds typed trigger text, valid or not. A valid
    /// draft is already in the profile, but its text is still the person's.
    pub fn has_trigger_drafts(&self) -> bool {
        !self.trigger_drafts.is_empty() || !self.invalid_trigger_drafts.is_empty()
    }

    /// Whether the active profile already binds `keys` to `command` in
    /// `context` on this OS, compared as the strokes pressed here.
    pub fn has_active_key(
        &self,
        command: &AppCommandId,
        context: ShortcutContext,
        keys: &ShortcutTrigger,
    ) -> bool {
        let Some(wanted) = resolved_strokes(keys, self.platform) else {
            return false;
        };
        let profile = self.profiles.active_profile();
        profile.bindings.iter().enumerate().any(|(index, binding)| {
            binding.applies_on(self.platform)
                && binding.context == context
                && matches!(&binding.action, ShortcutBindingAction::Command(c) if c == command)
                && binding.triggers.iter().any(|trigger| {
                    resolved_strokes(trigger, self.platform).as_ref() == Some(&wanted)
                        && !is_shadowed_by_unbind(profile, index, trigger, self.platform)
                })
        })
    }

    /// The conflicts of the active profile `command` takes part in on `keys`
    /// in `context`: what the page's State column marks on that row.
    pub fn key_conflicts(
        &self,
        command: &AppCommandId,
        context: ShortcutContext,
        keys: &ShortcutTrigger,
    ) -> Vec<BindingConflict> {
        let Some(wanted) = resolved_strokes(keys, self.platform) else {
            return Vec::new();
        };
        self.active_conflicts()
            .into_iter()
            .filter(|conflict| {
                conflict.context == context
                    && conflict.sequence == wanted
                    && (&conflict.first_command == command || &conflict.second_command == command)
            })
            .collect()
    }

    pub fn into_profiles(self) -> ShortcutProfileSet {
        self.profiles
    }

    fn apply_active_trigger(
        &mut self,
        slot: BindingSlot,
        trigger: ShortcutTrigger,
    ) -> Result<(), ProfileLoadError> {
        let profile = self.profiles.active_profile_mut();
        let target = profile
            .bindings
            .get_mut(slot.binding)
            .and_then(|binding| binding.triggers.get_mut(slot.trigger))
            .ok_or_else(|| {
                tracing::warn!(
                    target: "signex::keymap",
                    "shortcut edit dropped: its binding is no longer in the active profile"
                );
                ProfileLoadError::UnknownBindingSlot
            })?;
        *target = trigger;
        Ok(())
    }

    fn clear_trigger_drafts(&mut self) {
        self.trigger_drafts.clear();
        self.invalid_trigger_drafts.clear();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeymapEditorProfile {
    pub id: String,
    pub name: String,
    pub kind: ShortcutProfileKind,
    pub binding_count: usize,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeymapEditorRow {
    /// Which binding trigger this row is, so an edit reaches this row and
    /// no other (#1378).
    pub slot: BindingSlot,
    pub command: Option<AppCommandId>,
    /// Coarse editor-surface bucket used to group rows in the editor.
    /// Rows without command metadata fall back to [`CommandGroup::General`].
    pub group: CommandGroup,
    pub category: String,
    pub label: String,
    pub context: ShortcutContext,
    /// The trigger as shown on this OS (Apple symbols on macOS), or the
    /// draft the user typed.
    pub trigger: String,
    /// `trigger` with the key names in en-US, so search finds a key by its
    /// English name under any language.
    pub trigger_english: String,
    /// The trigger in profile-file spelling, the form that parses back to
    /// the same strokes; `trigger` does not on macOS.
    pub trigger_config: String,
    pub trigger_valid: bool,
    pub keyboard_editable: bool,
    /// A later `Unbind` of this command on this trigger and context shadows
    /// the row: it is listed, but the shortcut does not work.
    pub unbound: bool,
    /// A command with no key in the profile: recording one adds a binding
    /// ([`KeymapEditorModel::unassigned_rows_in_with`]).
    pub unassigned: bool,
    pub source: KeymapEditorSource,
}

impl KeymapEditorRow {
    /// Case-insensitive substring match on the row's label, command id or
    /// current trigger text. An empty (or whitespace-only) query matches
    /// every row. Never panics — safe on empty / odd input.
    pub fn matches_query_in(&self, i18n: &signex_i18n::I18n, query: &str) -> bool {
        let query = query.trim();
        let needle = i18n.fold_for_search(query);
        if needle.is_empty() {
            return true;
        }
        // Key names and command ids are not language text: fold them without
        // the Turkic rules, which would turn `INS` into `ıns` and lose `ins`.
        let key_needle = query.to_lowercase();
        let has_key = |text: &str| text.to_lowercase().contains(&key_needle);
        i18n.fold_for_search(&self.label).contains(&needle)
            || has_key(&self.trigger)
            // A translated key name is language text: `SİL` folds to `sil`.
            || i18n.fold_for_search(&self.trigger).contains(&needle)
            || has_key(&self.trigger_english)
            || self
                .command
                .as_ref()
                .is_some_and(|command| has_key(command.as_str()))
    }

    /// [`Self::matches_query_in`] under en-US.
    #[cfg(test)]
    pub fn matches_query(&self, query: &str) -> bool {
        self.matches_query_in(signex_i18n::I18n::en_us_ref(), query)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeymapEditorSource {
    BuiltIn(String),
    Custom(String),
}

impl From<ShortcutProfile> for KeymapEditorModel {
    fn from(profile: ShortcutProfile) -> Self {
        let active = profile.id.clone();
        let profiles = ShortcutProfileSet::new([profile], active)
            .expect("single-profile editor model uses its profile as active");
        Self::new(profiles)
    }
}

/// The strokes a key sequence presses on `platform`; `None` for a gesture.
fn resolved_strokes(
    trigger: &ShortcutTrigger,
    platform: Platform,
) -> Option<Vec<crate::keymap::KeyStroke>> {
    match trigger {
        ShortcutTrigger::KeySequence(strokes) => Some(
            strokes
                .iter()
                .map(|stroke| stroke.resolved_for(platform))
                .collect(),
        ),
        ShortcutTrigger::PointerGesture(_) => None,
    }
}

/// Where a new key for `command` applies: the one editor it acts in, else
/// everywhere.
pub fn default_context(command: &AppCommandId) -> ShortcutContext {
    match signex_commands::catalog::required_contexts(command) {
        Some([only]) => *only,
        _ => ShortcutContext::Global,
    }
}

fn is_unbind_binding(binding: &ShortcutBinding) -> bool {
    matches!(binding.action, ShortcutBindingAction::Unbind(_))
}

/// An `Unbind` trigger that cancels an earlier `Command` row of the same
/// command, context and trigger is that row's `unbound` flag, not a row of
/// its own. Any other `Unbind` (no matching row) stays listed, so the
/// editor can still show it (#1378).
fn unbind_only_cancels_a_row(
    profile: &ShortcutProfile,
    binding_index: usize,
    trigger: &ShortcutTrigger,
    platform: Platform,
) -> bool {
    let binding = &profile.bindings[binding_index];
    let ShortcutBindingAction::Unbind(command) = &binding.action else {
        return false;
    };
    profile.bindings[..binding_index].iter().any(|earlier| {
        earlier.applies_on(platform)
            && matches!(&earlier.action, ShortcutBindingAction::Command(c) if c == command)
            && earlier.context == binding.context
            && earlier.triggers.contains(trigger)
    })
}

/// Whether a binding after `binding_index` unbinds the same command on the
/// same context and trigger, which makes that `Command` row dead.
fn is_shadowed_by_unbind(
    profile: &ShortcutProfile,
    binding_index: usize,
    trigger: &ShortcutTrigger,
    platform: Platform,
) -> bool {
    let binding = &profile.bindings[binding_index];
    let ShortcutBindingAction::Command(command) = &binding.action else {
        return false;
    };
    profile.bindings[binding_index + 1..].iter().any(|later| {
        later.applies_on(platform)
            && matches!(&later.action, ShortcutBindingAction::Unbind(c) if c == command)
            && later.context == binding.context
            && later.triggers.contains(trigger)
    })
}
