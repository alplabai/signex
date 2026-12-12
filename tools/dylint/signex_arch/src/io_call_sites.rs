//! `io_call_sites`: one fact per call (or fn-item use) whose type-resolved
//! callee has a catalogue name or a listed path prefix, and one per impl
//! method of a catalogue name. Facts, not verdicts: the census decides which
//! callee is IO (docs/architecture/io-census.md, "The type-resolved callers").

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind, ImplItem, ImplItemKind, Node};
use rustc_lint::{LateContext, LateLintPass, LintContext};
use rustc_middle::ty::{GenericArgsRef, Instance, InstanceKind, TypeVisitableExt};
use rustc_span::Span;
use serde_json::{Value, json};

use crate::config::Config;

dylint_linting::declare_lint! {
    /// Reports type-resolved call facts as JSON messages for the IO census.
    pub IO_CALL_SITES,
    Warn,
    "a call fact for the IO census"
}

pub struct IoCallSites {
    config: Config,
}

impl IoCallSites {
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

dylint_linting::impl_lint_pass!(IoCallSites => [IO_CALL_SITES]);

/// Crate-qualified, by definition site, not re-export:
/// `krate::module::Type::new`.
pub(crate) fn path_of(cx: &LateContext<'_>, id: DefId) -> String {
    use rustc_middle::ty::print::{
        with_no_trimmed_paths, with_no_visible_paths, with_resolve_crate_name,
    };
    with_resolve_crate_name!(with_no_trimmed_paths!(with_no_visible_paths!(
        cx.tcx.def_path_str(id)
    )))
}

/// The module a definition lives in.
pub(crate) fn module_of(cx: &LateContext<'_>, id: DefId) -> String {
    let mut at = id;
    while let Some(parent) = cx.tcx.opt_parent(at) {
        at = parent;
        if matches!(cx.tcx.def_kind(at), DefKind::Mod) {
            break;
        }
    }
    path_of(cx, at)
}

/// `(file, line, column)` of a span, the file as `relative` names it. A span
/// made by a macro is placed at the macro call.
pub(crate) fn place(
    cx: &LateContext<'_>,
    root: Option<&str>,
    span: Span,
) -> (String, usize, usize) {
    let span = if span.from_expansion() {
        span.source_callsite()
    } else {
        span
    };
    let loc = cx.sess().source_map().lookup_char_pos(span.lo());
    let name = loc.file.name.prefer_local_unconditionally().to_string();
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    (relative(&name, &cwd, root), loc.line, loc.col.0 + 1)
}

/// A source file name as a `/`-separated path relative to the repository
/// root (else to `cwd`). rustc names a file relative to its working folder
/// (a nested workspace's folder for the cell worker) or absolute (a path
/// dependency, an upstream crate); both land on one name. A file outside
/// the root (std, a registry crate) stays absolute.
pub(crate) fn relative(name: &str, cwd: &str, root: Option<&str>) -> String {
    let unify = |s: &str| s.replace('\\', "/");
    let absolute = |s: &str| s.starts_with('/') || s.as_bytes().get(1) == Some(&b':');
    let name = unify(name);
    let joined = if absolute(&name) {
        name
    } else {
        format!("{}/{name}", unify(cwd))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let full = parts.join("/");
    let base = unify(root.unwrap_or(cwd));
    let base = base.trim_end_matches('/');
    let same = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    match full.get(..base.len()) {
        Some(head) if same(head, base) && full[base.len()..].starts_with('/') => {
            full[base.len() + 1..].to_owned()
        }
        _ => full,
    }
}

#[cfg(test)]
mod tests {
    use super::relative;

    #[test]
    fn files_are_named_relative_to_the_repository_root() {
        let root = Some("/repo");
        assert_eq!(
            relative("crates/a/src/lib.rs", "/repo", root),
            "crates/a/src/lib.rs"
        );
        // A nested workspace: rustc runs in its folder.
        assert_eq!(
            relative("src/main.rs", "/repo/crates/w", root),
            "crates/w/src/main.rs"
        );
        assert_eq!(
            relative("../a/src/lib.rs", "/repo/crates/w", root),
            "crates/a/src/lib.rs"
        );
        assert_eq!(
            relative("/repo/crates/a/src/lib.rs", "/repo/crates/w", root),
            "crates/a/src/lib.rs"
        );
        assert_eq!(
            relative("/rustc/abc/library/std/src/fs.rs", "/repo", root),
            "/rustc/abc/library/std/src/fs.rs"
        );
        assert_eq!(
            relative("/repository/x.rs", "/repo", root),
            "/repository/x.rs"
        );
        assert_eq!(
            relative("crates\\a\\src\\lib.rs", "D:\\repo", Some("D:/repo")),
            "crates/a/src/lib.rs"
        );
    }
}

fn end_line(cx: &LateContext<'_>, span: Span) -> usize {
    let span = if span.from_expansion() {
        span.source_callsite()
    } else {
        span
    };
    cx.sess().source_map().lookup_char_pos(span.hi()).line
}

/// Where a call lands.
enum Landing {
    /// Not a trait method: the callee itself.
    Free,
    /// A trait method whose impl (or default method) is known at the call.
    Known(DefId),
    /// A trait method reached through `dyn` or a generic bound: a port call.
    Port,
    /// A trait method on a concrete receiver the lint could not resolve.
    Unresolved,
}

fn resolve<'tcx>(cx: &LateContext<'tcx>, id: DefId, args: GenericArgsRef<'tcx>) -> Landing {
    if cx.tcx.trait_of_assoc(id).is_none() {
        return Landing::Free;
    }
    // The trait's `Self`: `dyn Trait`, or a type parameter (a generic bound,
    // `Self` in a default body), makes the call a port call.
    let is_port = args
        .types()
        .next()
        .is_some_and(|self_ty| self_ty.is_trait() || self_ty.has_param());
    let fallback = if is_port {
        Landing::Port
    } else {
        Landing::Unresolved
    };
    // Typeck records no args at some calls; resolving those would ICE.
    if args.len() != cx.tcx.generics_of(id).count() {
        return fallback;
    }
    match Instance::try_resolve(cx.tcx, cx.typing_env(), id, args) {
        Ok(Some(inst)) if matches!(inst.def, InstanceKind::Virtual(..)) => Landing::Port,
        Ok(Some(inst)) => Landing::Known(inst.def_id()),
        Ok(None) | Err(_) => fallback,
    }
}

fn is_callee(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
    matches!(
        cx.tcx.parent_hir_node(expr.hir_id),
        Node::Expr(Expr { kind: ExprKind::Call(callee, _), .. }) if callee.hir_id == expr.hir_id
    )
}

impl IoCallSites {
    fn place(&self, cx: &LateContext<'_>, span: Span) -> (String, usize, usize) {
        place(cx, self.config.root.as_deref(), span)
    }

    /// A catalogue name defined in the repository (a file under the root:
    /// not std, not a registry crate), or a listed path prefix.
    fn wanted(&self, cx: &LateContext<'_>, name: &str, def: DefId) -> bool {
        if self.config.names.contains(name) {
            let (file, _, _) = self.place(cx, cx.tcx.def_span(def));
            if !file.starts_with('/') && !std::path::Path::new(&file).is_absolute() {
                return true;
            }
        }
        let path = path_of(cx, def);
        self.config
            .paths
            .iter()
            .any(|prefix| path.starts_with(prefix.as_str()))
    }

    fn def_fields(
        &self,
        cx: &LateContext<'_>,
        key: &str,
        id: DefId,
        fact: &mut serde_json::Map<String, Value>,
    ) {
        let (file, line, _) = self.place(cx, cx.tcx.def_span(id));
        let path = path_of(cx, id);
        let module = module_of(cx, id);
        fact.insert(key.into(), json!(path));
        fact.insert(format!("{key}_file"), json!(file));
        fact.insert(format!("{key}_line"), json!(line));
        fact.insert(format!("{key}_role"), json!(self.config.role_of(&module)));
        fact.insert(format!("{key}_module"), json!(module));
    }

    fn emit(&self, cx: &LateContext<'_>, span: Span, fact: Value) {
        cx.emit_span_lint(
            IO_CALL_SITES,
            span,
            rustc_errors::DiagDecorator(|diag: &mut rustc_errors::Diag<'_, ()>| {
                diag.primary_message(fact.to_string());
            }),
        );
    }
}

impl<'tcx> LateLintPass<'tcx> for IoCallSites {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        let typeck = cx.typeck_results();
        let (shape, id, args) = match expr.kind {
            ExprKind::Call(callee, _) => {
                let ExprKind::Path(ref qpath) = callee.kind else {
                    return;
                };
                let Res::Def(DefKind::Fn | DefKind::AssocFn, id) =
                    cx.qpath_res(qpath, callee.hir_id)
                else {
                    return;
                };
                ("call", id, typeck.node_args(callee.hir_id))
            }
            ExprKind::MethodCall(..) => {
                let Some(id) = typeck.type_dependent_def_id(expr.hir_id) else {
                    return;
                };
                ("method", id, typeck.node_args(expr.hir_id))
            }
            // A fn item used as a value: `.map(confine::resolve)`.
            ExprKind::Path(ref qpath) if !is_callee(cx, expr) => {
                let Res::Def(DefKind::Fn | DefKind::AssocFn, id) = cx.qpath_res(qpath, expr.hir_id)
                else {
                    return;
                };
                ("fn-ref", id, typeck.node_args(expr.hir_id))
            }
            _ => return,
        };
        let name = cx.tcx.item_name(id);
        let landing = resolve(cx, id, args);
        let landed = match landing {
            Landing::Known(r) if r != id => Some(r),
            _ => None,
        };
        let mut defs = vec![id];
        defs.extend(landed);
        if !defs.iter().any(|&d| self.wanted(cx, name.as_str(), d)) {
            return;
        }
        let (file, line, col) = self.place(cx, expr.span);
        let site_module = module_of(cx, expr.hir_id.owner.to_def_id());
        let mut fact = serde_json::Map::new();
        fact.insert("fact".into(), json!("call"));
        fact.insert(
            "crate".into(),
            json!(cx.tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE).as_str()),
        );
        fact.insert("file".into(), json!(file));
        fact.insert("line".into(), json!(line));
        fact.insert("col".into(), json!(col));
        fact.insert("end".into(), json!(end_line(cx, expr.span)));
        fact.insert("shape".into(), json!(shape));
        fact.insert("name".into(), json!(name.as_str()));
        fact.insert("role".into(), json!(self.config.role_of(&site_module)));
        fact.insert("module".into(), json!(site_module));
        self.def_fields(cx, "callee", id, &mut fact);
        if let Some(r) = landed {
            self.def_fields(cx, "impl", r, &mut fact);
        }
        // `dyn`: a trait method whose impl is not known here. A port call
        // (`dyn` or generic) is not the caller's IO (#3484, decided
        // 2026-12-05); `unresolved` marks a concrete receiver the lint could
        // not resolve, which the census joins with the `impl` facts.
        let unresolved = matches!(landing, Landing::Unresolved);
        fact.insert(
            "dyn".into(),
            json!(unresolved || matches!(landing, Landing::Port)),
        );
        fact.insert("unresolved".into(), json!(unresolved));
        self.emit(cx, expr.span, Value::Object(fact));
    }

    /// An impl method of a catalogue name: which trait method it implements,
    /// so the census can join an `unresolved` call to its impls. A `dyn` or
    /// generic call is a port call and is not joined (#3484, decided
    /// 2026-12-05).
    fn check_impl_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx ImplItem<'tcx>) {
        if !matches!(item.kind, ImplItemKind::Fn(..)) {
            return;
        }
        let id = item.owner_id.to_def_id();
        let name = cx.tcx.item_name(id);
        if !self.config.names.contains(name.as_str()) {
            return;
        }
        let Some(trait_fn) = cx.tcx.associated_item(id).trait_item_def_id() else {
            return;
        };
        let mut fact = serde_json::Map::new();
        fact.insert("fact".into(), json!("impl"));
        fact.insert(
            "crate".into(),
            json!(cx.tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE).as_str()),
        );
        fact.insert("name".into(), json!(name.as_str()));
        fact.insert("trait_fn".into(), json!(path_of(cx, trait_fn)));
        self.def_fields(cx, "impl", id, &mut fact);
        self.emit(cx, cx.tcx.def_span(id), Value::Object(fact));
    }
}
