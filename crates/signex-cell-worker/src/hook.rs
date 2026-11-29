//! The sandbox audit hook. It is a C-level hook (`PySys_AddAuditHook`),
//! put in before the interpreter starts, so it sees every interpreter and
//! no Python code can take it out. It allows everything while the worker
//! loads the libraries, and from [`enter_cell_mode`] on (no way back) asks
//! `SandboxPolicy` about every event it has a rule for.
//!
//! Two things a hook alone does not see are closed here too: extension
//! modules are loaded only through [`create_dynamic`], which checks the
//! file's folder; and a path object whose conversion the cell could have
//! changed is not trusted (see [`path_text`]).

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use pyo3::exceptions::PyPermissionError;
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyInt, PyString, PyTuple, PyType};
use signex_notebook::cell::{
    Access, Refusal, RefusalKind, SandboxPolicy, THREAD_EVENT, UNREADABLE, may_start_thread,
    rules_on,
};

use crate::paths::RealProbe;

static POLICY: OnceLock<SandboxPolicy> = OnceLock::new();
static CELL_MODE: AtomicBool = AtomicBool::new(false);
/// The threads the cell started (review 3, minor 3).
static CELL_THREADS: AtomicU32 = AtomicU32::new(0);
static REFUSAL: Mutex<Option<Refusal>> = Mutex::new(None);
/// `_imp.create_dynamic`, `create_builtin` and `exec_builtin` as they were,
/// held only here.
static LOADER: OnceLock<Loader> = OnceLock::new();
/// The path classes whose conversion is trusted, and what they and the
/// modules they call were when the cell started.
static PATH_TYPES: OnceLock<PathTypes> = OnceLock::new();

struct Loader {
    create_dynamic: Py<PyAny>,
    create_builtin: Py<PyAny>,
    exec_builtin: Py<PyAny>,
    namespace: Py<PyAny>,
}

/// A namespace (a class's `__dict__`, a module's) and each of its entries:
/// the key and the address of the value it held.
type Namespace = (Py<PyAny>, Vec<(Py<PyAny>, usize)>);

struct PathTypes {
    types: Vec<Py<PyType>>,
    fspath: Py<PyAny>,
    /// Each namespace and its entries, as they were when the cell started.
    namespaces: Vec<Namespace>,
}

pub(crate) fn set_policy(policy: SandboxPolicy) {
    let _first = POLICY.set(policy);
}

type HookFunction = unsafe extern "C" fn(*const c_char, *mut ffi::PyObject, *mut c_void) -> c_int;

unsafe extern "C" {
    fn PySys_AddAuditHook(hook: Option<HookFunction>, user_data: *mut c_void) -> c_int;
}

/// Put the hook in. Called before the interpreter starts.
pub(crate) fn install() -> Result<(), String> {
    // SAFETY: allowed before Py_Initialize; `audit` lives for the process.
    let added = unsafe { PySys_AddAuditHook(Some(audit), std::ptr::null_mut()) };
    if added == 0 {
        Ok(())
    } else {
        Err("the sandbox hook could not be put in".into())
    }
}

/// From now on every event is asked about. There is no way back.
#[pyfunction]
pub(crate) fn enter_cell_mode() {
    CELL_MODE.store(true, Ordering::Release);
}

/// The refusal that ended the cell, as JSON, if one did.
#[pyfunction]
pub(crate) fn take_refusal() -> Option<String> {
    let taken = REFUSAL
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    taken.and_then(|refusal| serde_json::to_string(&refusal).ok())
}

unsafe extern "C" fn audit(
    event: *const c_char,
    args: *mut ffi::PyObject,
    _: *mut c_void,
) -> c_int {
    if !CELL_MODE.load(Ordering::Acquire) {
        return 0;
    }
    // SAFETY: CPython hands a NUL-terminated event name.
    let event = unsafe { CStr::from_ptr(event) }.to_string_lossy();
    if !rules_on(&event) {
        return 0;
    }
    let decided = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: an audit hook runs with the GIL held, and `args` is a
        // tuple borrowed for the call.
        let py = unsafe { Python::assume_gil_acquired() };
        let args = unsafe { Bound::from_borrowed_ptr(py, args) };
        let texts = match args.downcast::<PyTuple>() {
            Ok(tuple) => texts_of(py, tuple),
            Err(_) => Vec::new(),
        };
        check_event(&event, &texts).map_err(|error| error.restore(py))
    }));
    match decided {
        Ok(Ok(())) => 0,
        Ok(Err(())) => -1,
        Err(_) => {
            // SAFETY: the GIL is held; a panic is a refusal.
            let py = unsafe { Python::assume_gil_acquired() };
            PyPermissionError::new_err("the notebook sandbox failed and refused this").restore(py);
            -1
        }
    }
}

fn check_event(event: &str, texts: &[String]) -> PyResult<()> {
    let Some(policy) = POLICY.get() else {
        return Err(PyPermissionError::new_err(
            "the notebook sandbox has no rules",
        ));
    };
    if event == THREAD_EVENT && !may_start_thread(CELL_THREADS.fetch_add(1, Ordering::AcqRel)) {
        return Err(refuse(Refusal {
            kind: RefusalKind::TooManyThreads,
            call: event.to_string(),
        }));
    }
    // The policy decides each path by its text first and asks the
    // filesystem only about a path already inside one of its folders.
    policy
        .check_raw_event(event, texts, &RealProbe)
        .map_err(refuse)
}

fn refuse(refusal: Refusal) -> PyErr {
    let text = refusal.error_text();
    *REFUSAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(refusal);
    PyPermissionError::new_err(text)
}

/// The event's arguments as text; the policy resolves the paths.
fn texts_of(py: Python<'_>, args: &Bound<'_, PyTuple>) -> Vec<String> {
    args.iter().map(|arg| path_text(py, &arg)).collect()
}

/// An argument as text without running any code the cell wrote: a `str`
/// or `bytes` by its contents when they are exact text (no lone
/// surrogate, valid UTF-8), an `int`, `None`, and a path object of the
/// standard library's own classes while neither they nor the modules they
/// call were changed. Anything else is [`UNREADABLE`], which the policy
/// refuses: a path is never judged by a lossy copy of it.
fn path_text(py: Python<'_>, arg: &Bound<'_, PyAny>) -> String {
    if let Ok(text) = arg.downcast::<PyString>() {
        return text
            .to_str()
            .map_or_else(|_| UNREADABLE.to_string(), str::to_string);
    }
    if let Ok(bytes) = arg.downcast::<PyBytes>() {
        return std::str::from_utf8(bytes.as_bytes())
            .map_or_else(|_| UNREADABLE.to_string(), str::to_string);
    }
    if arg.is_none() {
        return "None".into();
    }
    if arg.is_instance_of::<PyInt>() {
        return arg
            .extract::<i64>()
            .map_or_else(|_| UNREADABLE.to_string(), |n| n.to_string());
    }
    let Some(trusted) = PATH_TYPES.get() else {
        return UNREADABLE.into();
    };
    let kind = arg.get_type();
    let known = trusted.types.iter().any(|ty| kind.is(ty.bind(py)));
    if !known || !unchanged(py, trusted) {
        return UNREADABLE.into();
    }
    trusted
        .fspath
        .call1(py, (arg,))
        .and_then(|text| text.extract::<String>(py))
        .unwrap_or_else(|_| UNREADABLE.into())
}

fn unchanged(py: Python<'_>, trusted: &PathTypes) -> bool {
    trusted.namespaces.iter().all(|(namespace, entries)| {
        let namespace = namespace.bind(py);
        namespace.len().is_ok_and(|len| len == entries.len())
            && entries.iter().all(|(key, value)| {
                namespace
                    .get_item(key.bind(py))
                    .is_ok_and(|now| now.as_ptr() as usize == *value)
            })
    })
}

/// Note the standard path classes and the namespaces their conversion
/// reads, as they are before the cell runs.
pub(crate) fn trust_path_types(py: Python<'_>) -> PyResult<()> {
    let pathlib = py.import("pathlib")?;
    let mut types = Vec::new();
    let mut namespaces = Vec::new();
    for name in [
        "PurePath",
        "PurePosixPath",
        "PureWindowsPath",
        "Path",
        "PosixPath",
        "WindowsPath",
    ] {
        let ty = pathlib.getattr(name)?.downcast_into::<PyType>()?;
        for base in ty.getattr("__mro__")?.try_iter()? {
            namespaces.push(snapshot(&base?.getattr("__dict__")?)?);
        }
        types.push(ty.unbind());
    }
    for module in [
        "pathlib",
        "pathlib._local",
        "pathlib._abc",
        "os",
        "posixpath",
        "ntpath",
        "genericpath",
    ] {
        if let Ok(module) = py.import(module) {
            namespaces.push(snapshot(&module.getattr("__dict__")?)?);
        }
    }
    let fspath = py.import("os")?.getattr("fspath")?.unbind();
    let _first = PATH_TYPES.set(PathTypes {
        types,
        fspath,
        namespaces,
    });
    Ok(())
}

fn snapshot(namespace: &Bound<'_, PyAny>) -> PyResult<Namespace> {
    let mut entries = Vec::new();
    for item in namespace.call_method0("items")?.try_iter()? {
        let (key, value): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item?.extract()?;
        entries.push((key.unbind(), value.as_ptr() as usize));
    }
    Ok((namespace.clone().unbind(), entries))
}

/// Load extension modules only through the check: `_imp.create_dynamic`
/// takes the file's folder to the policy and loads exactly the file it
/// checked; `_imp` itself cannot be made again to get the old loader back.
pub(crate) fn guard_loader(py: Python<'_>) -> PyResult<()> {
    let imp = py.import("_imp")?;
    let loader = Loader {
        create_dynamic: imp.getattr("create_dynamic")?.unbind(),
        create_builtin: imp.getattr("create_builtin")?.unbind(),
        exec_builtin: imp.getattr("exec_builtin")?.unbind(),
        namespace: py.import("types")?.getattr("SimpleNamespace")?.unbind(),
    };
    let _first = LOADER.set(loader);
    imp.setattr("create_dynamic", wrap_pyfunction!(create_dynamic, py)?)?;
    imp.setattr("create_builtin", wrap_pyfunction!(create_builtin, py)?)?;
    imp.setattr("exec_builtin", wrap_pyfunction!(exec_builtin, py)?)?;
    Ok(())
}

fn loader() -> PyResult<&'static Loader> {
    LOADER
        .get()
        .ok_or_else(|| PyPermissionError::new_err("the notebook sandbox has no loader"))
}

/// The text of `spec`'s attribute `name`, only when it is a plain `str`.
fn plain_attr(spec: &Bound<'_, PyAny>, name: &str) -> PyResult<String> {
    let value = spec.getattr(name)?;
    if value.is_exact_instance_of::<PyString>() {
        Ok(value.downcast::<PyString>()?.to_string_lossy().into_owned())
    } else {
        Err(refuse(Refusal {
            kind: signex_notebook::cell::RefusalKind::NativeCode,
            call: format!("load {name}"),
        }))
    }
}

#[pyfunction]
#[pyo3(signature = (spec, file = None))]
fn create_dynamic(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
    file: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    let name = plain_attr(spec, "name")?;
    let policy = POLICY
        .get()
        .ok_or_else(|| PyPermissionError::new_err("the notebook sandbox has no rules"))?;
    // Outside every folder it stays outside, with no filesystem call.
    let origin = policy.resolve(&plain_attr(spec, "origin")?, false, &RealProbe);
    policy
        .check(&Access::NativeCode {
            call: format!("import {name}"),
            path: Some(origin.clone()),
        })
        .map_err(refuse)?;
    let loader = loader()?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("name", &name)?;
    kwargs.set_item("origin", &origin)?;
    let checked = loader.namespace.call(py, (), Some(&kwargs))?;
    match file {
        Some(file) => loader.create_dynamic.call1(py, (checked, file)),
        None => loader.create_dynamic.call1(py, (checked,)),
    }
}

/// `_imp` and the interpreter modules are not made again once the cell
/// runs.
fn builtin_allowed(name: &str) -> bool {
    !CELL_MODE.load(Ordering::Acquire) || name != "_imp"
}

#[pyfunction]
fn create_builtin(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let name = plain_attr(spec, "name")?;
    if !builtin_allowed(&name) {
        return Err(refuse(Refusal {
            kind: signex_notebook::cell::RefusalKind::NativeCode,
            call: format!("import {name}"),
        }));
    }
    let loader = loader()?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("name", &name)?;
    kwargs.set_item("origin", "built-in")?;
    let checked = loader.namespace.call(py, (), Some(&kwargs))?;
    loader.create_builtin.call1(py, (checked,))
}

#[pyfunction]
fn exec_builtin(py: Python<'_>, module: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let name = module
        .getattr("__name__")
        .ok()
        .filter(|name| name.is_exact_instance_of::<PyString>())
        .map(|name| name.to_string())
        .unwrap_or_default();
    if !builtin_allowed(&name) || (name.is_empty() && CELL_MODE.load(Ordering::Acquire)) {
        return Err(refuse(Refusal {
            kind: signex_notebook::cell::RefusalKind::NativeCode,
            call: format!("import {name}"),
        }));
    }
    loader()?.exec_builtin.call1(py, (module,))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 2, minor 16: `_imp` (and with it the unwrapped loader) is not
    /// made again once the cell runs; other built-ins still load.
    #[test]
    fn imp_is_not_made_again_once_the_cell_runs() {
        assert!(builtin_allowed("_imp"), "the start-up may");
        enter_cell_mode();
        assert!(!builtin_allowed("_imp"));
        assert!(builtin_allowed("math"));
    }
}
