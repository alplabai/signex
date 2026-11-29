//! The interpreter: started isolated from the runtime folder (no user
//! site, no `PYTHONPATH`, no `PYTHONHOME` from anyone's environment, the
//! working folder not on the path), then the bridge loads the libraries,
//! the hook's guards go in, the last OS limits close, and the cell runs.

use std::ffi::CString;
use std::mem::MaybeUninit;
use std::path::Path;

use pyo3::exceptions::PyRuntimeError;
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::PyModule;
use signex_cell_runtime::WorkerRequest;
use signex_notebook::cell::{RunOutput, WorkerProblem};

use crate::hook;

/// The Python half of the worker: the `signex` module, the captured
/// output, the figures.
const BRIDGE: &str = include_str!("bridge.py");

/// Start CPython isolated, with `home` as its home.
pub(crate) fn start(home: &Path) -> Result<(), String> {
    hook::install()?;
    let home = CString::new(home.to_string_lossy().into_owned())
        .map_err(|_| "the runtime folder's path holds a NUL".to_string())?;
    // SAFETY: the config is initialised by CPython before it is read, set
    // through CPython's own setters, cleared once, and the interpreter is
    // started once, from this thread.
    unsafe {
        let mut config = MaybeUninit::<ffi::PyConfig>::uninit();
        ffi::PyConfig_InitIsolatedConfig(config.as_mut_ptr());
        let config = config.as_mut_ptr();
        (*config).install_signal_handlers = 0;
        (*config).site_import = 1;
        let status = ffi::PyConfig_SetBytesString(config, &raw mut (*config).home, home.as_ptr());
        if ffi::PyStatus_Exception(status) != 0 {
            ffi::PyConfig_Clear(config);
            return Err("the Python home could not be set".into());
        }
        let status = ffi::Py_InitializeFromConfig(config);
        ffi::PyConfig_Clear(config);
        if ffi::PyStatus_Exception(status) != 0 {
            return Err("Python did not start from the runtime folder".into());
        }
    }
    Ok(())
}

/// Run the cell of `request`; `close_os` runs once the libraries are
/// loaded and before the cell, and must close the last OS limits. The
/// bridge's `prepare` starts outside the project and moves into it last
/// (review 3, blocker 1: no file of the project is read before the
/// sandbox closes).
pub(crate) fn run_cell(
    request: &WorkerRequest,
    close_os: impl FnOnce(&WorkerRequest) -> Result<(), WorkerProblem>,
) -> Result<RunOutput, WorkerProblem> {
    let inside = |why: String| WorkerProblem::InsideWorker { why };
    let json = serde_json::to_string(request).map_err(|error| inside(error.to_string()))?;
    let mut closed = Ok(());
    let reply = Python::with_gil(|py| -> PyResult<String> {
        let worker = PyModule::new(py, "_signex_worker")?;
        worker.add_function(wrap_pyfunction!(hook::enter_cell_mode, &worker)?)?;
        worker.add_function(wrap_pyfunction!(hook::take_refusal, &worker)?)?;
        py.import("sys")?
            .getattr("modules")?
            .set_item("_signex_worker", &worker)?;
        let code = CString::new(BRIDGE)?;
        let bridge = PyModule::from_code(py, &code, c"signex_bridge.py", c"signex_bridge")?;
        let state = bridge.call_method1("prepare", (json,))?;
        hook::guard_loader(py)?;
        hook::trust_path_types(py)?;
        if let Err(problem) = close_os(request) {
            closed = Err(problem);
            return Err(PyRuntimeError::new_err("the sandbox did not close"));
        }
        hook::enter_cell_mode();
        bridge.call_method1("execute", (state,))?.extract()
    });
    closed?;
    let reply = reply.map_err(|error| inside(format!("the cell could not be run: {error}")))?;
    serde_json::from_str(&reply)
        .map_err(|error| inside(format!("the cell's answer did not read: {error}")))
}
