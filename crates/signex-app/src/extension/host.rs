//! The installed extensions, held in the application model, and the routing
//! of `Message::Extension` to its owner.

use std::fmt;
use std::path::Path;

use iced::Task;
use signex_commands::catalog::{CommandMetadata, InstalledCatalog};
use signex_i18n::{ids, t};

use super::points::DocumentKey;
use super::task_guard::guard_for;
use super::{
    Extension, ExtensionCommand, ExtensionId, ExtensionMsg, ExtensionPoints, InvalidExtensionName,
    PreferenceValues, RegisterError,
};
use crate::app::Message;
use crate::app::command::{AppCommands, AppCommandsBuilder, with_built_in_routes};

/// One installed extension and what it registered.
pub(super) struct Installed {
    pub(super) id: ExtensionId,
    pub(super) extension: Box<dyn Extension>,
    pub(super) points: ExtensionPoints,
    /// Its preference values as last loaded or saved, for its Preferences
    /// page; `None` before `load_preferences`.
    pub(super) preference_values: Option<PreferenceValues>,
}

/// The extensions a binary installed at boot. Empty in the Community binary.
///
/// Lives in the `Signex` model; `Signex::update` is the only place that
/// calls into an extension after install.
#[derive(Default)]
pub struct ExtensionHost {
    pub(super) installed: Vec<Installed>,
    /// The built-in commands with what these extensions added, made by
    /// [`Self::install`] and moved into the app that takes the extensions;
    /// `None` when there are none, and the app keeps the built-in ones.
    commands: Option<AppCommands>,
    /// Whether an app took these extensions, or served its first request
    /// without any: its commands, panels and rows are fixed from then on.
    fixed: bool,
    /// The title bar item whose popover is open, by key (#3072).
    pub(super) open_item: Option<&'static str>,
    /// The lease refusals already shown in Messages (#3076).
    pub(crate) lease_notes: super::lease::LeaseNotes,
    /// The active context and whether a change of it is owed (#3085).
    pub(super) context: super::context::ContextFeed,
    /// Whether the command running now is an agent's (#4039): set by
    /// `Signex::with_origin` for its length, and read each time an
    /// extension's `update` is called.
    pub(crate) agent_origin: bool,
    /// The extension panels and the surface on screen, as last read
    /// (#4039).
    pub(super) shown: super::shown::ShownChrome,
    /// The detached panel windows a `close_message` closed (#4039): once
    /// the OS reports one gone, its panel stays closed, not docked again as
    /// after the person's close. By window, so a close the OS never
    /// reports leaves a later window of the same panel alone.
    pub(crate) panel_windows_closing: Vec<iced::window::Id>,
    /// The documents each extension opened from content, and whether a
    /// save has written each one yet (#4043).
    pub(crate) written: super::writes::OpenedDocuments,
    /// The project data the extensions' Project Options sections stored,
    /// and what each file holds of it (#3901).
    pub(crate) data_saves: super::project_data_saved::SavedDataNotices,
    /// The unreviewed-work reasons a close or quit prompt lists, and the
    /// ones the person waived with Close anyway (#3897).
    pub(crate) close_check: super::close_check::CloseCheck,
    /// The extension panel whose body the pointer is over, by key (#4151):
    /// the panel of the main window keys go to.
    pub(super) pointer_panel: Option<&'static str>,
}

/// Why a set of extensions cannot be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InstallError {
    /// An extension's name is not a valid [`ExtensionId`].
    InvalidName(InvalidExtensionName),
    /// Two extensions gave the same name.
    DuplicateName(String),
    /// An extension point (a catalog command, a panel, a row, a section or a
    /// preference) refused one of the extension's additions: the first
    /// refusal.
    Refused {
        /// The extension's name.
        extension: String,
        /// What was refused, and why.
        error: RegisterError,
    },
    /// The application's registry of commands would hold this id twice.
    DuplicateCommand(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(error) => fmt::Display::fmt(error, f),
            Self::DuplicateName(name) => {
                write!(f, "two extensions are named {name:?}")
            }
            Self::Refused { extension, error } => {
                write!(f, "extension {extension:?} was refused: {error}")
            }
            Self::DuplicateCommand(id) => write!(f, "the command {id:?} is registered twice"),
        }
    }
}

impl std::error::Error for InstallError {}

/// The registry of an app with `installed`: the built-in commands, then each
/// extension's in install order.
fn commands_with(installed: &[Installed]) -> Result<AppCommands, InstallError> {
    let twice = |id: &str| InstallError::DuplicateCommand(id.to_owned());
    let built_in = InstalledCatalog::built_in().map_err(|row| twice(row.0))?;
    installed
        .iter()
        .fold(with_built_in_routes(built_in), |registry, entry| {
            with_commands_of(&entry.points, registry)
        })
        .build()
        .map_err(|command| twice(command.0))
}

/// `registry` with the commands and queries of `points`, each under its own
/// row.
fn with_commands_of(points: &ExtensionPoints, registry: AppCommandsBuilder) -> AppCommandsBuilder {
    let registry = (points.commands.with_rows()).fold(registry, |registry, (row, command)| {
        registry.outside_command(row, command.clone())
    });
    (points.commands.queries()).fold(registry, |registry, query| {
        registry.outside_query(query.row(), query.clone())
    })
}

impl ExtensionHost {
    /// Install `extensions` in order: check each name, then let each one
    /// register its additions. Refuses the whole set if a name is invalid or
    /// taken, a point refused an addition, or an id would be registered
    /// twice, so a binary never runs with half its extensions.
    pub fn install(extensions: Vec<Box<dyn Extension>>) -> Result<Self, InstallError> {
        let mut installed: Vec<Installed> = Vec::with_capacity(extensions.len());
        for mut extension in extensions {
            let id = ExtensionId::new(extension.name()).map_err(InstallError::InvalidName)?;
            if installed.iter().any(|other| other.id == id) {
                return Err(InstallError::DuplicateName(id.name().to_owned()));
            }
            let mut points = ExtensionPoints::new(id.clone());
            extension.register(&mut points);
            if let Some(error) = points.first_error() {
                return Err(InstallError::Refused {
                    extension: id.name().to_owned(),
                    error,
                });
            }
            installed.push(Installed {
                id,
                extension,
                points,
                preference_values: None,
            });
        }
        let commands = (!installed.is_empty())
            .then(|| commands_with(&installed))
            .transpose()?;
        Ok(Self {
            installed,
            commands,
            ..Self::default()
        })
    }

    /// The registry an app with these extensions runs by, for a caller that
    /// has no app: the one [`Self::install`] built, or the same built with no
    /// extension in it.
    pub(crate) fn into_commands(self) -> Result<AppCommands, InstallError> {
        match self.commands {
            Some(commands) => Ok(commands),
            None => commands_with(&self.installed),
        }
    }

    /// The app serves a request, a command or a query: its set of extensions
    /// is fixed from here on, one that was never installed too, so no answer
    /// is given by another set than the one before it.
    pub(crate) fn fix(&mut self) {
        self.fixed = true;
    }

    /// Is no extension installed?
    pub fn is_empty(&self) -> bool {
        self.installed.is_empty()
    }

    /// The installed extensions' ids, in install order.
    pub fn ids(&self) -> impl Iterator<Item = &ExtensionId> {
        self.installed.iter().map(|entry| &entry.id)
    }

    /// What each installed extension registered, in install order.
    pub fn points(&self) -> impl Iterator<Item = &ExtensionPoints> {
        self.installed.iter().map(|entry| &entry.points)
    }

    /// The installed command `id`. Only an `ext.` id can name one, and only
    /// its owner's table is searched.
    pub fn command(&self, id: &str) -> Option<&ExtensionCommand> {
        let rest = id.strip_prefix(signex_commands::EXTENSION_ID_PREFIX)?;
        let (name, _) = rest.split_once('.')?;
        self.installed
            .iter()
            .find(|entry| entry.id.name() == name)
            .and_then(|entry| entry.points.commands.get(id))
    }

    /// Every installed command, by extension in install order, then in the
    /// order each extension added them.
    pub fn commands(&self) -> impl Iterator<Item = &ExtensionCommand> {
        self.installed
            .iter()
            .flat_map(|entry| entry.points.commands.iter())
    }

    /// Every installed extension's marks on the document at `document`, in
    /// install order (#3068). `document_key` is
    /// `DocumentState::document_path_key`, asked now.
    pub(crate) fn canvas_marks_on<'a>(
        &'a self,
        document: &'a Path,
        document_key: DocumentKey<'a>,
    ) -> impl Iterator<Item = &'a super::points::CanvasMark> {
        self.installed
            .iter()
            .flat_map(move |entry| entry.points.canvas_marks.on(document, document_key))
    }

    /// The document at `from` is now at `to`: every extension's marks on it
    /// follow.
    pub(crate) fn move_canvas_marks(
        &mut self,
        from: &Path,
        to: &Path,
        document_key: DocumentKey<'_>,
    ) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_marks
                .move_document(from, to, document_key);
        }
    }

    /// The document at `document` closed: every extension's marks on it go.
    pub(crate) fn drop_canvas_marks(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_marks
                .drop_document(document, document_key);
        }
    }

    /// Hand `message` to the one extension it names: a title bar item's
    /// press opens or closes its popover (from a command too, through
    /// `TitleBarItemInvoked`), a mark layer's change goes to the
    /// layer, a message for a panel, a Start-screen section or the title
    /// bar item to it, else to the extension itself. A message for an id
    /// that is not installed is dropped. `document_key` keys a document a
    /// mark change names.
    pub(crate) fn route(
        &mut self,
        message: ExtensionMsg,
        document_key: DocumentKey<'_>,
    ) -> Task<Message> {
        // A hidden item gets no press (#4039).
        if self.presses_hidden_title_bar_item(&message) {
            tracing::debug!(
                extension = message.extension().name(),
                "dropped a press of a hidden title bar item"
            );
            return Task::none();
        }
        if self.toggle_title_bar_item(&message) {
            return Task::none();
        }
        // The requester the message carries, or the command client whose
        // run it arrives in (#4045).
        let requester = super::requester::effective(message.requester(), self.agent_origin);
        let owner = message.extension().clone();
        let guarded = |task: Task<Message>| guard_for(task, requester, &owner);
        // A command's press of one of the extension's items (#4039). Its
        // update's task passes the same guard as any other.
        if let Some(task) = self.invoke_title_bar_item(&message) {
            return guarded(task);
        }
        let Some(entry) = self
            .installed
            .iter_mut()
            .find(|entry| entry.id == *message.extension())
        else {
            tracing::warn!(
                extension = message.extension().name(),
                "dropped a message for an extension that is not installed"
            );
            return Task::none();
        };
        // A mark layer's change is the host's to apply (#3068).
        if let Some(key) = message.view()
            && let Some(change) = message.payload::<super::points::MarksChanged>()
            && entry.points.canvas_marks.apply(key, change, document_key)
        {
            return Task::none();
        }
        // So is an overlay layer's.
        if let Some(key) = message.view()
            && let Some(change) = message.payload::<super::points::OverlaysChanged>()
            && entry
                .points
                .canvas_overlays
                .apply(key, change, document_key)
        {
            return Task::none();
        }
        // And a legend slot's (#4150).
        if let Some(key) = message.view()
            && let Some(change) = message.payload::<super::points::LegendChanged>()
            && entry.points.canvas_legend.apply(key, change, document_key)
        {
            return Task::none();
        }
        if let Some(view) = message.view().and_then(|key| entry.points.view_mut(key)) {
            return guarded(view.update(message));
        }
        if let Some(item) = message
            .view()
            .and_then(|key| entry.points.title_bar.view_mut(key))
        {
            return guarded(item.update(message));
        }
        // A saved preference shows on the extension's Preferences page.
        if let Some(saved) = message.payload::<super::PreferenceSaved>()
            && saved.result.is_ok()
        {
            let values = entry
                .preference_values
                .get_or_insert_with(|| entry.points.preferences.values_from(&Default::default()));
            values.set(saved.key, saved.value.clone());
        }
        guarded(entry.extension.update(message))
    }
}

impl crate::app::Signex {
    /// The model with `extensions` installed. Called once at boot, before
    /// the first update. A panel the saved dock layout names under a key
    /// an installed extension registered is docked where it was saved. The
    /// extensions' `.ftl` files join the message catalog, and their commands
    /// and queries the registry the app runs by, and the keymap's names.
    ///
    /// The set is fixed then, or by the first request, command or query the
    /// app serves if that comes first: a later call changes nothing and says
    /// so in Messages.
    pub fn with_extensions(mut self, extensions: ExtensionHost) -> Self {
        self.install_extensions(extensions);
        self
    }

    /// [`Self::with_extensions`] on the app in place, for the window's boxed
    /// boot (#3797).
    pub fn install_extensions(&mut self, extensions: ExtensionHost) {
        if self.extensions.fixed {
            say_extensions_came_late(self, &extensions);
            return;
        }
        self.extensions = ExtensionHost {
            fixed: true,
            ..extensions
        };
        if let Some(commands) = self.extensions.commands.take() {
            self.commands = commands;
        }
        let host = &self.extensions;
        self.document_view
            .dock
            .adopt_extension_panels(|key| host.panel(key));
        // Hidden title bar items and shown panels hold from the first frame.
        self.sync_extension_chrome();
        if self.extensions.is_empty() {
            return;
        }
        self.ui_state.extension_commands = self.extensions.command_names();
        if !self.extensions.message_files().is_empty() {
            self.relocalize_for_extensions();
        }
        self.ui_state.refresh_shortcut_sections();
        // The first frame shows a side at the width its panels ask (#4152);
        // only then is the boot window size fitted before the real one.
        if self.extensions.asks_dock_width() {
            self.fit_side_docks_to_window();
        }
    }

    /// The installed extensions.
    pub fn extensions(&self) -> &ExtensionHost {
        &self.extensions
    }

    /// The catalog row of `command` in the registry the app runs by, which
    /// holds the built-in rows and the installed extensions'.
    pub fn command_metadata(
        &self,
        command: &signex_commands::AppCommandId,
    ) -> Option<&'static CommandMetadata> {
        self.commands.row(command.as_str())
    }
}

/// The Messages warning for `late`, a set of extensions that came once `app`
/// had its own and is not installed.
fn say_extensions_came_late(app: &crate::app::Signex, late: &ExtensionHost) {
    let names: Vec<&str> = late.ids().map(ExtensionId::name).collect();
    crate::diagnostics::log_worded_warning(
        t!(
            app.ui_state.i18n,
            ids::NOTICE_EXTENSIONS_CAME_LATE,
            "count" => names.len(),
            "extensions" => names.join(", "),
        )
        .into_string(),
    );
}
