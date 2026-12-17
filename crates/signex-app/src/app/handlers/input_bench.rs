//! The input bench in the app (#3946). For a script: open the document, find
//! where to point, play it on a thread of its own, and quit. For a person:
//! wait for the time asked for. Then print the table. The rest is in
//! `crate::input_bench`; `docs/PERFORMANCE.md` has the how.

use std::path::PathBuf;

use signex_types::theme::ThemeId;

use iced::advanced::widget::operation::{Operation, Outcome, Text};
use iced::advanced::widget::{Id, operate};
use iced::{Point, Rectangle, Subscription, Task};

use super::pan_zoom_bench::{selected_adapter, write_file};
use crate::app::{Message, Signex, UiMsg};
use crate::input_bench::{
    self, Facts, InputBench, InputBenchConfig, InputBenchMsg, LOAD_TIMEOUT, Phase, Player, Row,
    Run, SETTLE, Shown, Source, Targets,
};

/// Whether a graphics processor draws: llvmpipe, lavapipe, WARP and the
/// software renderer have none.
fn has_gpu(adapter: &str) -> bool {
    let is_software = [
        "llvmpipe",
        "lavapipe",
        "swiftshader",
        "basic render",
        "vello",
    ]
    .iter()
    .any(|name| adapter.to_lowercase().contains(name));
    !is_software && adapter != "unknown"
}

/// [`InputBenchMsg::Recorded`] after `wait`.
fn recorded_after(wait: std::time::Duration) -> Task<Message> {
    Task::future(async move {
        crate::io_ports::sleep(wait).await;
        Message::InputBench(InputBenchMsg::Recorded)
    })
}

/// `work` on a thread of its own, and `done` with what came of it.
fn job<T: Clone + Send + 'static>(
    done: fn(Result<T, String>) -> InputBenchMsg,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Task<Message> {
    Task::future(async move {
        let result = crate::io_ports::worker::run_job(work).await;
        Message::InputBench(done(result.unwrap_or_else(Err)))
    })
}

fn locked(player: &std::sync::Mutex<Player>) -> std::sync::MutexGuard<'_, Player> {
    player
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Signex {
    /// [`Signex::boot`] with the bench armed, and for a script with its
    /// document open in place of the command line's.
    pub fn boot_input_bench(
        config: InputBenchConfig,
        paths: Vec<PathBuf>,
    ) -> (Box<Self>, Task<Message>) {
        let recorded = match config.source {
            Source::Person(_) => recorded_after(SETTLE),
            Source::Sample | Source::Document(_) => Task::none(),
        };
        let (mut app, task) = Self::boot_boxed(paths);
        app.benches.input = Some(InputBench::new(config));
        input_bench::listen();
        (app, Task::batch([task, recorded]))
    }

    /// Looks for the script's document ten times a second, and is gone before
    /// the script begins: each message would draw a frame.
    pub(crate) fn input_bench_subscription(&self) -> Subscription<Message> {
        match &self.benches.input {
            Some(bench)
                if bench.phase != Phase::Running
                    && !matches!(bench.config.source, Source::Person(_)) =>
            {
                iced::time::every(std::time::Duration::from_millis(100))
                    .map(|at| Message::InputBench(InputBenchMsg::Ticked(at)))
            }
            _ => Subscription::none(),
        }
    }

    pub(crate) fn dispatch_input_bench_message(&mut self, msg: InputBenchMsg) -> Task<Message> {
        let canvas = self.input_bench_canvas();
        let Some(bench) = self.benches.input.as_mut() else {
            // A recording lets the bench go once the table is asked for: a
            // table it could not write is told here.
            if let InputBenchMsg::Written(Err(why)) = &msg {
                eprintln!("INPUT-BENCH FAILED {why}");
                crate::diagnostics::log_error_line(format!("Input bench: {why}"));
            }
            return Task::none();
        };
        match msg {
            InputBenchMsg::Recorded => self.input_bench_recorded(),
            InputBenchMsg::Ticked(at) => self.input_bench_ticked(at, canvas),
            InputBenchMsg::Located {
                window,
                scale,
                labels,
            } => self.input_bench_located(window, scale, &labels, canvas),
            InputBenchMsg::Acted(Err(why)) | InputBenchMsg::Compared(Err(why)) => {
                self.input_bench_failed(why)
            }
            InputBenchMsg::Acted(Ok(shown)) => self.judge_input_bench_check(shown),
            InputBenchMsg::Compared(Ok(())) => {
                if let Some(run) = self.run_mut() {
                    run.at += 1;
                }
                self.next_input_bench_check()
            }
            InputBenchMsg::Finished(Err(why)) | InputBenchMsg::Written(Err(why)) => {
                self.input_bench_failed(why)
            }
            InputBenchMsg::Finished(Ok(sent)) => {
                bench.sent = sent;
                self.switch_input_bench_theme()
            }
            InputBenchMsg::ThemeRested => self.switch_input_bench_theme(),
            InputBenchMsg::Written(Ok(())) => self.flush_quit_writes_then(iced::exit()),
        }
    }

    /// A recording starts, or its time is up and its table is written.
    fn input_bench_recorded(&mut self) -> Task<Message> {
        let Some(bench) = self.benches.input.as_mut() else {
            return Task::none();
        };
        let Source::Person(time) = bench.config.source else {
            return Task::none();
        };
        if bench.phase != Phase::Running {
            bench.phase = Phase::Running;
            bench.adapter = selected_adapter();
            input_bench::forget();
            println!(
                "INPUT-BENCH recording for {} s: use the app as usual",
                time.as_secs()
            );
            return recorded_after(time);
        }
        let written = self.write_input_bench(input_bench::recorded);
        self.benches.input = None;
        written
    }

    /// The document is still opening, the app settles, or the run begins.
    fn input_bench_ticked(
        &mut self,
        at: iced::time::Instant,
        canvas: Option<Rectangle>,
    ) -> Task<Message> {
        let Some(bench) = self.benches.input.as_mut() else {
            return Task::none();
        };
        match bench.phase {
            Phase::Loading { since } => {
                let since = since.unwrap_or(at);
                let wants_3d = bench.config.view_3d;
                if wants_3d && self.has_active_pcb() && self.board_3d_in_view().is_none() {
                    return self.handle_board_3d(crate::app::Board3dMsg::Toggled);
                }
                let canvas = canvas.filter(|_| !wants_3d || self.board_3d_in_view().is_some());
                let Some(bench) = self.benches.input.as_mut() else {
                    return Task::none();
                };
                if canvas.is_some() {
                    bench.phase = Phase::Settling { until: at + SETTLE };
                } else if at - since > LOAD_TIMEOUT {
                    return self.input_bench_failed("the document did not open".into());
                } else {
                    bench.phase = Phase::Loading { since: Some(since) };
                }
                Task::none()
            }
            Phase::Settling { until } if at >= until => {
                bench.phase = Phase::Running;
                bench.adapter = selected_adapter();
                self.locate_for_input_bench()
            }
            Phase::Settling { .. } | Phase::Running => Task::none(),
        }
    }

    /// The window is found: where to point, and the checks and the script.
    fn input_bench_located(
        &mut self,
        window: u64,
        scale: f32,
        labels: &[(String, Rectangle)],
        canvas: Option<Rectangle>,
    ) -> Task<Message> {
        let in_3d = self.board_3d_in_view().is_some();
        let flat = !in_3d && (self.has_active_pcb() || self.has_active_schematic());
        let part = self.input_bench_part().filter(|_| flat);
        let Some(mut targets) = canvas.and_then(|canvas| targets(canvas, part, labels)) else {
            return self.input_bench_failed("nothing to point at".into());
        };
        // The drag of a part on a board does not move it yet; see #3946.
        targets.drags = !self.has_active_pcb();
        targets.knows_view = flat;
        targets.orbit = in_3d.then(|| targets.canvas.center());
        targets.wheels = self.input_bench_tab_kind() != Some("library");
        // The handle between the canvas and a right dock, if open.
        let window_width = self.ui_state.window_size.0;
        let right = targets.canvas.x + targets.canvas.width;
        targets.dock_edge = (flat && right + 40.0 < window_width)
            .then(|| Point::new(right + 2.5, targets.canvas.center().y));
        targets.tabs = self.input_bench_tabs(labels, targets.canvas);
        targets.keeps_selected = self
            .benches
            .input
            .as_ref()
            .is_some_and(|bench| bench.config.selected);
        if let Some(empty) = self.input_bench_empty_board_spot().filter(|_| flat) {
            targets.empty = empty;
        }
        let player = match Player::new(window, scale) {
            Ok(player) => player,
            Err(why) => return self.input_bench_failed(why),
        };
        let steps = input_bench::script(&targets);
        println!(
            "INPUT-BENCH moves the mouse for about {} s. Move it yourself to stop.",
            10 + input_bench::length(&steps).as_secs()
        );
        let before = self.input_bench_facts();
        if let Some(bench) = self.benches.input.as_mut() {
            bench.run = Some(Run {
                player: std::sync::Arc::new(std::sync::Mutex::new(player)),
                steps,
                checks: input_bench::checks(&targets),
                at: 0,
                before,
            });
        }
        self.next_input_bench_check()
    }

    fn run_mut(&mut self) -> Option<&mut Run> {
        self.benches.input.as_mut()?.run.as_mut()
    }

    fn input_bench_facts(&self) -> Facts {
        let interaction = &self.interaction_state;
        let (selected, zoom) = if self.has_active_pcb() {
            let selection = interaction.pcb_selection.selection();
            (!selection.is_empty(), interaction.pcb_canvas.zoom_percent())
        } else {
            let canvas = interaction.active_canvas();
            (!canvas.selected.is_empty(), canvas.zoom_percent())
        };
        Facts {
            cursor: (self.ui_state.cursor_x, self.ui_state.cursor_y),
            selected,
            zoom,
            part: self.input_bench_selected_part(),
        }
    }

    /// Where the one selected part is: a footprint, or a symbol on a sheet.
    fn input_bench_selected_part(&self) -> Option<(f64, f64)> {
        let interaction = &self.interaction_state;
        if let Some(board) = self.active_pcb() {
            let selection = interaction.pcb_selection.selection();
            let mut items = selection.items();
            let (Some(pcb_geom::ItemRef::Footprint(id)), None) = (items.next(), items.next())
            else {
                return None;
            };
            let part = board.footprints.iter().find(|part| part.uuid == id)?;
            return Some((part.position.x, part.position.y));
        }
        let [item] = &interaction.active_canvas().selected[..] else {
            return None;
        };
        let sheet = self.active_schematic()?;
        let part = sheet.symbols.iter().find(|part| part.uuid == item.uuid)?;
        Some((part.position.x, part.position.y))
    }

    /// Where the picture of the check at hand goes: beside the table.
    fn input_bench_picture(&self) -> Option<PathBuf> {
        let bench = self.benches.input.as_ref()?;
        let (out, run) = (bench.config.out.as_ref()?, bench.run.as_ref()?);
        let name = run.checks.get(run.at)?.name.replace(' ', "-");
        Some(out.with_extension(format!("{:02}-{name}.png", run.at + 1)))
    }

    /// The next check, or the script once all are done.
    fn next_input_bench_check(&mut self) -> Task<Message> {
        let before = self.input_bench_facts();
        let file = self.input_bench_picture();
        let Some(run) = self.run_mut() else {
            return Task::none();
        };
        run.before = before;
        let player = run.player.clone();
        let Some(check) = run.checks.get(run.at).cloned() else {
            println!("INPUT-BENCH {} checks passed", run.checks.len());
            let steps = run.steps.clone();
            return job(InputBenchMsg::Finished, move || {
                input_bench::forget();
                locked(&player).play(&steps)
            });
        };
        job(InputBenchMsg::Acted, move || {
            input_bench::act(&mut locked(&player), &check, file.as_deref())
        })
    }

    /// Whether the check at hand changed what it should. The message that
    /// brought us here has everything drawn anew, for the comparison.
    fn judge_input_bench_check(&mut self, shown: Shown) -> Task<Message> {
        let after = self.input_bench_facts();
        let file = self.input_bench_picture();
        let Some(run) = self.run_mut() else {
            return Task::none();
        };
        let Some(check) = run.checks.get(run.at) else {
            return Task::none();
        };
        if let Some(why) = check.failure(&run.before, &after, &shown) {
            return self.input_bench_failed(why);
        }
        let (player, name) = (run.player.clone(), check.name);
        let frames = input_bench::frames();
        job(InputBenchMsg::Compared, move || {
            let file = file.as_deref();
            input_bench::compare(&mut locked(&player), name, &shown.after, frames, file)
        })
    }

    /// The next theme switch, timed from here to its frame; after the last
    /// one, the table.
    fn switch_input_bench_theme(&mut self) -> Task<Message> {
        let theme = match self.ui_state.theme_id {
            ThemeId::GraphiteLight => ThemeId::GraphiteDark,
            ThemeId::GraphiteDark => ThemeId::GraphiteLight,
        };
        let Some(bench) = self.benches.input.as_mut() else {
            return Task::none();
        };
        if bench.themes.len() == input_bench::THEME_SWITCHES {
            let (sent, themes) = (std::mem::take(&mut bench.sent), bench.themes.clone());
            return self.write_input_bench(move || input_bench::measured(&sent, &themes));
        }
        bench.themes.push(iced::time::Instant::now());
        let rested = Task::future(async {
            crate::io_ports::sleep(input_bench::THEME_REST).await;
            Message::InputBench(InputBenchMsg::ThemeRested)
        });
        Task::batch([Task::done(Message::Ui(UiMsg::ThemeChanged(theme))), rested])
    }

    /// The kind of document measured, its parts, and whether the GPU mount
    /// draws it.
    fn input_bench_document(&self) -> (&'static str, usize, bool) {
        if let Some(board) = self.active_pcb() {
            let gpu = self.pcb_on_gpu(&self.interaction_state.pcb_canvas);
            let document = if self.board_3d_in_view().is_some() {
                "board-3d"
            } else {
                "board"
            };
            (document, board.footprints.len(), gpu)
        } else if let Some(sheet) = self.active_schematic() {
            ("sheet", sheet.symbols.len(), self.schematic_on_gpu())
        } else {
            (self.input_bench_tab_kind().unwrap_or("none"), 0, false)
        }
    }

    /// What the table says about the run: its build, system, document and
    /// what drew it; and whether a graphics processor drew.
    fn input_bench_context(&self, adapter: &str, source: &Source) -> (String, bool) {
        let (document, parts, gpu) = self.input_bench_document();
        let canvas = self.input_bench_canvas().unwrap_or_default();
        let build = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let timed = match source {
            Source::Person(_) => "used by a person, from the arrival in the window",
            Source::Sample | Source::Document(_) => "played, from the sending",
        };
        // What this run may use: in a container or a batch job often less than
        // the computer has, and then every time is longer.
        let cores = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
        let load = load().map_or_else(String::new, |load| format!(" load={load:.1}"));
        let context = format!(
            "{timed}\nversion={} build={build} system={}/{} cores={cores}{load} document={document} parts={parts} \
             canvas={}x{} drawn_by={} msaa={} present_mode={} adapter=\"{}\"",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            canvas.width.round(),
            canvas.height.round(),
            if gpu { "gpu-mount" } else { "canvas" },
            crate::fonts::read_antialiasing_pref(),
            std::env::var("ICED_PRESENT_MODE").unwrap_or_else(|_| "default".into()),
            adapter,
        );
        let has_gpu = has_gpu(adapter);
        let context = if document == "board" {
            format!("{context}\nThe drag of a part is not measured on a board yet.")
        } else {
            context
        };
        let note = "A column from update on has all the work from the action to its frame: where \
                    the frame before it was still being made, that is two frames.";
        let context = if has_gpu {
            format!("{context}\n{note}")
        } else {
            format!(
                "{context}\n{note}\nNo graphics processor is named here, so only the counts and \
                 the columns from update to draw can be compared with another computer."
            )
        };
        (context, has_gpu)
    }

    /// The table of `rows` on the terminal, and in the files asked for. It
    /// names no file and no person: it is for pasting into an issue.
    fn write_input_bench(&self, rows: impl FnOnce() -> Vec<Row> + Send + 'static) -> Task<Message> {
        let Some(bench) = &self.benches.input else {
            return Task::none();
        };
        let out = bench.config.out.clone();
        let (context, has_gpu) = self.input_bench_context(&bench.adapter, &bench.config.source);
        Task::future(async move {
            let written = crate::io_ports::worker::run_job(move || {
                let rows = rows();
                let table = input_bench::table_text(&context, &rows, has_gpu);
                println!("{table}");
                let Some(out) = out else { return Ok(()) };
                write_file(&out, &table)?;
                write_file(&out.with_extension("csv"), &input_bench::csv_text(&rows))
            });
            let written = written.await.unwrap_or_else(|join| Err(join.to_string()));
            Message::InputBench(InputBenchMsg::Written(written))
        })
    }

    fn input_bench_failed(&mut self, why: String) -> Task<Message> {
        // Its player lets go of a button it still holds, before the quit
        // waits for anything.
        if let Some(bench) = self.benches.input.as_mut() {
            bench.run = None;
        }
        eprintln!("INPUT-BENCH FAILED {why}");
        crate::diagnostics::log_error("input bench", &anyhow::anyhow!(why));
        self.flush_quit_writes_then(iced::exit())
    }

    /// The canvas of the open document in the window, once it is laid out.
    fn input_bench_canvas(&self) -> Option<Rectangle> {
        let bounds = if let Some(view) = self.board_3d_in_view() {
            let ([x, y], [width, height]) = (view.origin, view.viewport);
            Rectangle {
                x,
                y,
                width,
                height,
            }
        } else if self.has_active_pcb() {
            self.interaction_state.pcb_canvas.viewport_bounds()
        } else if self.has_active_schematic() {
            self.interaction_state.active_canvas().viewport_bounds()
        } else if self.input_bench_tab_kind().is_some() {
            // The editors keep no bounds of their own: the document area.
            self.document_area_in(None)
        } else {
            return None;
        };
        (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
    }

    /// The tab of another document, then the one in front, found by their
    /// titles among the labels above the canvas, when two are open.
    fn input_bench_tabs(
        &self,
        labels: &[(String, Rectangle)],
        canvas: Rectangle,
    ) -> Option<[Point; 2]> {
        let docs = &self.document_state;
        let front = docs.tabs.get(docs.active_tab)?;
        let other = docs
            .tabs
            .iter()
            .enumerate()
            .find(|(at, _)| *at != docs.active_tab)?
            .1;
        let place = |title: &str| {
            labels
                .iter()
                .filter(|(text, bounds)| text == title && bounds.center().y < canvas.y)
                .map(|(_, bounds)| bounds.center())
                .next()
        };
        Some([place(&other.title)?, place(&front.title)?])
    }

    /// The kind of the tab in front, where it is an editor or the library.
    fn input_bench_tab_kind(&self) -> Option<&'static str> {
        let tab = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)?;
        match tab.kind {
            crate::app::TabKind::FootprintEditor(_) => Some("footprint"),
            crate::app::TabKind::SymbolEditor(_) => Some("symbol"),
            crate::app::TabKind::LibraryBrowser(_) => Some("library"),
            _ => None,
        }
    }

    /// The part nearest to the middle of the canvas, in the window. On a board
    /// one whose own body a click there picks, not a pad or a track on it: only
    /// that drags.
    fn input_bench_part(&mut self) -> Option<Point> {
        let canvas = self.input_bench_canvas()?;
        let parts: Vec<Point> = if let Some(board) = self.active_pcb() {
            let places: Vec<_> = (board.footprints.iter())
                .map(|part| (part.uuid, part.position))
                .collect();
            // As far as a click there reaches: a pad near the origin wins.
            let scale = self.interaction_state.pcb_canvas.camera_ref().scale();
            let reach = crate::pcb_canvas::hover_reach_mm(scale);
            let picked = |app: &mut Self, (id, at)| {
                let item = app.with_pcb_selection(|sel, board| sel.item_at(board, at, reach));
                item.flatten() == Some(pcb_geom::ItemRef::Footprint(id))
            };
            let bodies: Vec<_> = places
                .into_iter()
                .filter(|place| picked(self, *place))
                .collect();
            let camera = self.interaction_state.pcb_canvas.camera_ref();
            let on_screen = |at: signex_types::pcb::Point| {
                camera.world_to_screen(Point::new(at.x as f32, at.y as f32))
            };
            bodies.into_iter().map(|(_, at)| on_screen(at)).collect()
        } else {
            let (x, y, scale) = self.interaction_state.active_canvas().live_camera();
            let sheet = self.active_schematic()?;
            let on_screen = |at: signex_types::schematic::Point| {
                Point::new(at.x as f32 * scale + x, at.y as f32 * scale + y)
            };
            let symbols = sheet.symbols.iter();
            symbols.map(|part| on_screen(part.position)).collect()
        };
        let middle = Point::new(canvas.width / 2.0, canvas.height / 2.0);
        let nearest = parts
            .into_iter()
            .min_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)))?;
        Some(Point::new(canvas.x + nearest.x, canvas.y + nearest.y))
    }

    /// On a board, a spot clear of the canvas's own controls (the axes at the
    /// foot on the left, the zoom at the foot on the right) where a click
    /// picks nothing, as far as a click reaches.
    fn input_bench_empty_board_spot(&mut self) -> Option<Point> {
        if !self.has_active_pcb() {
            return None;
        }
        let canvas = self.input_bench_canvas()?;
        let scale = self.interaction_state.pcb_canvas.camera_ref().scale();
        let reach = crate::pcb_canvas::hover_reach_mm(scale);
        let candidates = [
            Point::new(40.0, 40.0),
            Point::new(40.0, canvas.height / 2.0),
            Point::new(canvas.width - 40.0, 40.0),
        ];
        candidates.into_iter().find_map(|local| {
            let world = self
                .interaction_state
                .pcb_canvas
                .camera_ref()
                .screen_to_world(local);
            let at = signex_types::pcb::Point::new(f64::from(world.x), f64::from(world.y));
            let item = self.with_pcb_selection(|sel, board| sel.item_at(board, at, reach));
            (item.flatten().is_none()).then(|| Point::new(canvas.x + local.x, canvas.y + local.y))
        })
    }

    fn locate_for_input_bench(&self) -> Task<Message> {
        let Some(main) = self.ui_state.main_window_id else {
            return Task::none();
        };
        iced::window::raw_id::<Message>(main).then(move |window| {
            iced::window::scale_factor(main).then(move |scale| {
                operate(Labels(Vec::new())).map(move |labels| {
                    Message::InputBench(InputBenchMsg::Located {
                        window,
                        scale,
                        labels,
                    })
                })
            })
        })
    }
}

/// How many programs wanted a core over the last minute, on average.
#[cfg(unix)]
fn load() -> Option<f64> {
    let mut load = 0.0;
    // SAFETY: it writes one number to the one place it is given.
    (unsafe { libc::getloadavg(&mut load, 1) } == 1).then_some(load)
}

/// Windows keeps no such number.
#[cfg(not(unix))]
fn load() -> Option<f64> {
    None
}

/// Every label of the window and where it is.
struct Labels(Vec<(String, Rectangle)>);

impl Operation<Vec<(String, Rectangle)>> for Labels {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Vec<(String, Rectangle)>>)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &mut dyn Text) {
        self.0.push((text.text().into_owned(), bounds));
    }

    fn finish(&self) -> Outcome<Vec<(String, Rectangle)>> {
        Outcome::Some(self.0.clone())
    }
}

fn targets(
    canvas: Rectangle,
    part: Option<Point>,
    labels: &[(String, Rectangle)],
) -> Option<Targets> {
    let mut titles: Vec<Point> = labels
        .iter()
        .map(|(_, bounds)| bounds.center())
        .filter(|at| at.y < crate::menu_bar::MENU_BAR_HEIGHT)
        .collect();
    titles.sort_by(|a, b| a.x.total_cmp(&b.x));
    let menu = titles.get(..3)?.try_into().ok()?;
    let mut quiet = Vec::new();
    // The bar beside the titles, and the panel left of the canvas.
    let free = titles.last()?.x + 80.0;
    let bar = Rectangle {
        x: free,
        y: 4.0,
        width: 400.0,
        height: crate::menu_bar::MENU_BAR_HEIGHT - 8.0,
    };
    quiet.push(("move on the menu bar", bar));
    if canvas.x > 100.0 {
        let panel = Rectangle {
            x: 12.0,
            y: canvas.y + canvas.height / 2.0,
            width: canvas.x - 40.0,
            height: canvas.height / 2.0 - 20.0,
        };
        quiet.push(("move on a panel", panel));
    }
    // Two tabs at the foot of the panel beside the canvas.
    let tab = |name: &str| {
        let named = labels.iter().filter(|(label, _)| label == name);
        let places = named.map(|(_, bounds)| bounds.center());
        places.max_by(|a, b| a.y.total_cmp(&b.y))
    };
    let buttons = tab("Components")
        .zip(tab("Projects"))
        .map(<[Point; 2]>::from);
    Some(Targets {
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
        drags: true,
        empty: Point::new(canvas.x + 24.0, canvas.y + canvas.height - 24.0),
        menu,
        buttons,
        quiet,
        canvas,
        part,
    })
}
