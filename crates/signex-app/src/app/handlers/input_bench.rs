//! The input bench in the app (#3946). For a script: open the document, find
//! where to point, play it on a thread of its own, and quit. For a person:
//! wait for the time asked for. Then print the table. The rest is in
//! `crate::input_bench`; `docs/PERFORMANCE.md` has the how.

use std::path::PathBuf;

use iced::advanced::widget::operation::{Operation, Outcome, Text};
use iced::advanced::widget::{Id, operate};
use iced::{Point, Rectangle, Subscription, Task};

use super::pan_zoom_bench::{selected_adapter, write_file};
use crate::app::{Message, Signex};
use crate::input_bench::{
    self, InputBench, InputBenchConfig, InputBenchMsg, LOAD_TIMEOUT, Phase, Row, SETTLE, Source,
    Targets,
};

/// [`InputBenchMsg::Recorded`] after `wait`.
fn recorded_after(wait: std::time::Duration) -> Task<Message> {
    Task::future(async move {
        tokio::time::sleep(wait).await;
        Message::InputBench(InputBenchMsg::Recorded)
    })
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
        app.input_bench = Some(InputBench::new(config));
        input_bench::listen();
        (app, Task::batch([task, recorded]))
    }

    /// Looks for the script's document ten times a second, and is gone before
    /// the script begins: each message would draw a frame.
    pub(crate) fn input_bench_subscription(&self) -> Subscription<Message> {
        match &self.input_bench {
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
        let Some(bench) = self.input_bench.as_mut() else {
            return Task::none();
        };
        match msg {
            InputBenchMsg::Recorded => {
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
                self.input_bench = None;
                written
            }
            InputBenchMsg::Ticked(at) => match bench.phase {
                Phase::Loading { since } => {
                    let since = since.unwrap_or(at);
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
            },
            InputBenchMsg::Located {
                window,
                scale,
                labels,
            } => {
                let part = self.input_bench_part();
                let Some(targets) = canvas.and_then(|canvas| targets(canvas, part, &labels)) else {
                    return self.input_bench_failed("nothing to point at".into());
                };
                input_bench::forget();
                let steps = input_bench::script(&targets);
                println!(
                    "INPUT-BENCH moves the mouse for about {} s. Move it yourself to stop.",
                    input_bench::length(&steps).as_secs()
                );
                Task::future(async move {
                    let played = crate::io_ports::worker::run_job(move || {
                        input_bench::play(window, scale, &steps)
                    });
                    let played = played.await.unwrap_or_else(|join| Err(join.to_string()));
                    Message::InputBench(InputBenchMsg::Finished(played))
                })
            }
            InputBenchMsg::Finished(Err(why)) | InputBenchMsg::Written(Err(why)) => {
                self.input_bench_failed(why)
            }
            InputBenchMsg::Finished(Ok(sent)) => {
                self.write_input_bench(move || input_bench::measured(&sent))
            }
            InputBenchMsg::Written(Ok(())) => self.flush_quit_writes_then(iced::exit()),
        }
    }

    /// The table of `rows` on the terminal, and in the files asked for. It
    /// names no file and no person: it is for pasting into an issue.
    fn write_input_bench(&self, rows: impl FnOnce() -> Vec<Row> + Send + 'static) -> Task<Message> {
        let Some(bench) = &self.input_bench else {
            return Task::none();
        };
        let out = bench.config.out.clone();
        let (document, parts, gpu) = if let Some(board) = self.active_pcb() {
            let gpu = self.pcb_on_gpu(&self.interaction_state.pcb_canvas);
            ("board", board.footprints.len(), gpu)
        } else if let Some(sheet) = self.active_schematic() {
            ("sheet", sheet.symbols.len(), self.schematic_on_gpu())
        } else {
            ("none", 0, false)
        };
        let canvas = self.input_bench_canvas().unwrap_or_default();
        let build = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let timed = match bench.config.source {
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
            bench.adapter,
        );
        // These have no graphics processor: llvmpipe, lavapipe, WARP.
        let is_software = [
            "llvmpipe",
            "lavapipe",
            "swiftshader",
            "basic render",
            "vello",
        ]
        .iter()
        .any(|name| bench.adapter.to_lowercase().contains(name));
        let context = if is_software || bench.adapter == "unknown" {
            format!(
                "{context}\nNo graphics processor is named here, so only the counts and the \
                 columns from update to draw can be compared with another computer."
            )
        } else {
            context
        };
        Task::future(async move {
            let written = crate::io_ports::worker::run_job(move || {
                let rows = rows();
                let table = input_bench::table_text(&context, &rows);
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
        eprintln!("INPUT-BENCH FAILED {why}");
        crate::diagnostics::log_error("input bench", &anyhow::anyhow!(why));
        self.flush_quit_writes_then(iced::exit())
    }

    /// The canvas of the open document in the window, once it is laid out.
    fn input_bench_canvas(&self) -> Option<Rectangle> {
        let bounds = if self.has_active_pcb() {
            self.interaction_state.pcb_canvas.viewport_bounds()
        } else if self.has_active_schematic() {
            self.interaction_state.active_canvas().viewport_bounds()
        } else {
            return None;
        };
        (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
    }

    /// The part nearest to the middle of the canvas, in the window.
    fn input_bench_part(&self) -> Option<Point> {
        let canvas = self.input_bench_canvas()?;
        let parts: Vec<Point> = if let Some(board) = self.active_pcb() {
            let camera = self.interaction_state.pcb_canvas.camera_ref();
            let on_screen = |at: signex_types::pcb::Point| {
                camera.world_to_screen(Point::new(at.x as f32, at.y as f32))
            };
            let footprints = board.footprints.iter();
            footprints.map(|part| on_screen(part.position)).collect()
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
        menu,
        buttons,
        quiet,
        canvas,
        part,
    })
}
