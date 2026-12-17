//! `type_uses`: the definitions a crate's types and modules reach, resolved
//! by type, for the UI-free state gate (scripts/check_uifree_state.sh). Three
//! fact kinds: one `adt` per struct, enum or union; one `field` per field,
//! with every definition its type reaches; one `module` per module, with
//! every definition its code names and the re-export modules it names it
//! through. Facts, not verdicts: which definition is allowed where is the
//! script's rule file (docs/architecture/io-census.md, "The type-resolved
//! callers").

use std::collections::{BTreeMap, BTreeSet};

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_hir::{Expr, HirId, Item, Path};
use rustc_lint::{LateContext, LateLintPass, LintContext};
use rustc_middle::ty::{self, Ty, TyCtxt, TypeSuperVisitable, TypeVisitable, TypeVisitor};
use rustc_span::Span;
use serde_json::{Value, json};

use crate::config::Config;
use crate::io_call_sites::{path_of, place};

dylint_linting::declare_lint! {
    /// Reports type-resolved type and module facts as JSON messages for the
    /// UI-free state gate.
    pub TYPE_USES,
    Warn,
    "a type or module fact for the UI-free state gate"
}

/// One name a module's code resolves: the definition, and the modules it is
/// reached through that do not define it (re-export modules).
type Use = (String, Vec<String>);

pub struct TypeUses {
    config: Config,
    /// Module path -> (its file, the names its code resolves).
    modules: BTreeMap<String, (String, BTreeSet<Use>)>,
    /// The `adt` and `field` facts, emitted at the crate span in
    /// `check_crate_post` so an `#[allow]` on an item or an external macro
    /// cannot drop them.
    facts: Vec<Value>,
    enabled: Option<bool>,
}

impl TypeUses {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            modules: BTreeMap::new(),
            facts: Vec::new(),
            enabled: None,
        }
    }
}

dylint_linting::impl_lint_pass!(TypeUses => [TYPE_USES]);

/// The definitions a field type reaches: ADTs, foreign types, `dyn` traits
/// and their projection items, alias items, and type parameters
/// (`param:<Name>`). Type aliases are already expanded by `type_of`.
struct Reached<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    defs: BTreeSet<String>,
}

impl<'tcx> TypeVisitor<TyCtxt<'tcx>> for Reached<'_, 'tcx> {
    fn visit_ty(&mut self, t: Ty<'tcx>) {
        match t.kind() {
            ty::Adt(def, _) => {
                self.defs.insert(path_of(self.cx, def.did()));
            }
            ty::Foreign(id) => {
                self.defs.insert(path_of(self.cx, *id));
            }
            ty::Dynamic(preds, ..) => {
                for id in preds
                    .principal_def_id()
                    .into_iter()
                    .chain(preds.auto_traits())
                    .chain(preds.projection_bounds().map(|p| p.skip_binder().def_id))
                {
                    self.defs.insert(path_of(self.cx, id));
                }
            }
            ty::Alias(_, alias) => {
                let id: DefId = match alias.kind {
                    ty::AliasTyKind::Projection { def_id } => def_id.into(),
                    ty::AliasTyKind::Inherent { def_id } => def_id.into(),
                    ty::AliasTyKind::Opaque { def_id } => def_id.into(),
                    ty::AliasTyKind::Free { def_id } => def_id.into(),
                };
                self.defs.insert(path_of(self.cx, id));
            }
            ty::Param(param) => {
                self.defs.insert(format!("param:{}", param.name));
            }
            _ => {}
        }
        t.super_visit_with(self);
    }
}

/// The modules of `path` that name a definition they do not define: for
/// each pair of segments `M::D` where `M` is a module, `M` is listed when
/// `D` does not live in `M` (a re-export, a `pub use`).
fn via_modules(cx: &LateContext<'_>, path: &Path<'_>) -> Vec<String> {
    path.segments
        .windows(2)
        .filter_map(|pair| match (pair[0].res, pair[1].res) {
            (Res::Def(DefKind::Mod, module), Res::Def(kind, next)) => {
                // `Color(1)` names the constructor, which lives in `Color`.
                let item = match kind {
                    DefKind::Ctor(..) => cx.tcx.parent(next),
                    _ => next,
                };
                (cx.tcx.opt_parent(item) != Some(module)).then(|| path_of(cx, module))
            }
            _ => None,
        })
        .collect()
}

impl TypeUses {
    fn enabled(&mut self, cx: &LateContext<'_>) -> bool {
        *self.enabled.get_or_insert_with(|| {
            let name = cx.tcx.crate_name(LOCAL_CRATE);
            self.config.type_use_crates.contains(name.as_str())
        })
    }

    fn place(&self, cx: &LateContext<'_>, span: Span) -> (String, usize) {
        let (file, line, _) = place(cx, self.config.root.as_deref(), span);
        (file, line)
    }

    fn emit(&self, cx: &LateContext<'_>, span: Span, fact: Value) {
        cx.emit_span_lint(
            TYPE_USES,
            span,
            rustc_errors::DiagDecorator(|diag: &mut rustc_errors::Diag<'_, ()>| {
                diag.primary_message(fact.to_string());
            }),
        );
    }

    /// Records that the module around `at` names `def`, reached through `via`.
    fn record(&mut self, cx: &LateContext<'_>, at: HirId, def: DefId, via: Vec<String>) {
        let local = cx.tcx.parent_module(at);
        let module = local.to_def_id();
        let path = path_of(cx, module);
        let def = path_of(cx, def);
        // The module's contents, not its `mod x;` line: an out-of-line
        // module's file is its own.
        let contents = cx.tcx.hir_get_module(local).0.spans.inner_span;
        let file = self.place(cx, contents).0;
        self.modules
            .entry(path)
            .or_insert_with(|| (file, BTreeSet::new()))
            .1
            .insert((def, via));
    }

    /// The macro whose expansion made `span`, if any.
    fn record_macro(&mut self, cx: &LateContext<'_>, at: HirId, span: Span) {
        if !span.from_expansion() {
            return;
        }
        if let Some(def) = span.ctxt().outer_expn_data().macro_def_id {
            self.record(cx, at, def, Vec::new());
        }
    }

    fn adt_facts(&mut self, cx: &LateContext<'_>, id: DefId) {
        let tcx = cx.tcx;
        let kind = match tcx.def_kind(id) {
            DefKind::Struct => "struct",
            DefKind::Enum => "enum",
            DefKind::Union => "union",
            _ => return,
        };
        let owner = path_of(cx, id);
        let (file, line) = self.place(cx, tcx.def_span(id));
        let module = path_of(
            cx,
            tcx.parent_module_from_def_id(id.expect_local()).to_def_id(),
        );
        let crate_name = tcx.crate_name(LOCAL_CRATE).to_string();
        self.facts
            .push(json!({"fact": "adt", "crate": crate_name, "kind": kind,
                               "def": owner, "module": module, "file": file, "line": line}));
        let adt = tcx.adt_def(id);
        // Projections (`<A as Tr>::Out`) are walked as written and as
        // normalized, so the type they stand for is judged too.
        let env = ty::TypingEnv::post_analysis(tcx, id);
        for variant in adt.variants() {
            let variant_name = adt.is_enum().then(|| variant.name.to_string());
            for field in &variant.fields {
                let mut reached = Reached {
                    cx,
                    defs: BTreeSet::new(),
                };
                let written = tcx.type_of(field.did).instantiate_identity();
                written.visit_with(&mut reached);
                match tcx.try_normalize_erasing_regions(env, written) {
                    Ok(normalized) => normalized.visit_with(&mut reached),
                    // Fail closed: a type the lint cannot resolve is never allowed.
                    Err(_) => {
                        reached
                            .defs
                            .insert(format!("unnormalized:{owner}.{}", field.name));
                    }
                }
                let (file, line) = self.place(cx, tcx.def_span(field.did));
                self.facts
                    .push(json!({"fact": "field", "crate": crate_name, "owner": owner,
                                       "variant": variant_name, "field": field.name.as_str(),
                                       "file": file, "line": line,
                                       "uses": reached.defs.into_iter().collect::<Vec<_>>()}));
            }
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for TypeUses {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        if self.enabled(cx) {
            self.adt_facts(cx, item.owner_id.to_def_id());
        }
    }

    /// Every path: its definition, and the re-export modules it goes through
    /// (a crate root too, for a `pub use` in lib.rs).
    fn check_path(&mut self, cx: &LateContext<'tcx>, path: &Path<'tcx>, at: HirId) {
        if !self.enabled(cx) {
            return;
        }
        self.record_macro(cx, at, path.span);
        let Res::Def(kind, def) = path.res else {
            return;
        };
        if matches!(
            kind,
            DefKind::TyParam | DefKind::ConstParam | DefKind::LifetimeParam
        ) {
            return;
        }
        let via = via_modules(cx, path);
        self.record(cx, at, def, via);
    }

    /// Method calls and overloaded operators resolve by type, not by path.
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if !self.enabled(cx) {
            return;
        }
        self.record_macro(cx, expr.hir_id, expr.span);
        // An `Expr` is always inside a body, so its typeck results exist.
        if let Some(def) = cx.typeck_results().type_dependent_def_id(expr.hir_id) {
            self.record(cx, expr.hir_id, def, Vec::new());
        }
    }

    fn check_crate_post(&mut self, cx: &LateContext<'tcx>) {
        if !self.enabled(cx) {
            return;
        }
        let crate_name = cx.tcx.crate_name(LOCAL_CRATE).to_string();
        let span = cx.tcx.def_span(LOCAL_CRATE.as_def_id());
        for fact in std::mem::take(&mut self.facts) {
            self.emit(cx, span, fact);
        }
        for (module, (file, uses)) in std::mem::take(&mut self.modules) {
            let uses: Vec<Value> = uses
                .into_iter()
                .map(|(def, via)| json!({"def": def, "via": via}))
                .collect();
            self.emit(
                cx,
                span,
                json!({"fact": "module", "crate": crate_name, "module": module,
                       "file": file, "uses": uses}),
            );
        }
    }
}
