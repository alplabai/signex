//! The canvas legend point (#4150): one slot per extension, under its
//! owner's prefix, holding one legend per document that the messages its
//! handle makes set and clear, kept with its document and cleared when its
//! extension stops.

use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_i18n_ids::Translatable;

use super::points::{
    CanvasLegend, CanvasLegendSlot, CanvasLegends, LegendChanged, LegendIcon, MarkTone,
};
use super::*;
use crate::app::Message;

fn id(name: &str) -> ExtensionId {
    ExtensionId::new(name).expect("a valid name")
}

fn legend(tone: MarkTone) -> CanvasLegend {
    CanvasLegend::new(
        LegendIcon::Swatch,
        Translatable::new(signex_i18n::ids::PANELS_KIND_TODO),
        tone,
    )
}

/// The change a slot's message carries, as the host reads it.
fn change(message: Message) -> (&'static str, LegendChanged) {
    let Message::Extension(message) = message else {
        panic!("a slot's message is an extension message");
    };
    let key = message.view().expect("addressed to the slot");
    let change = message
        .payload::<LegendChanged>()
        .expect("a legend change")
        .clone();
    (key, change)
}

#[test]
fn one_slot_per_extension_under_its_own_prefix_on_a_key_of_its_own() {
    let mut points = ExtensionPoints::new(id("sample"));
    assert_eq!(
        points.canvas_legend.add("ext.other.legend"),
        Err(RegisterError::NotOwned("ext.other.legend".into()))
    );
    let slot = points
        .canvas_legend
        .add("ext.sample.legend")
        .expect("its own");
    assert_eq!(slot.key(), "ext.sample.legend");
    assert_eq!(
        points.canvas_legend.add("ext.sample.second"),
        Err(RegisterError::SlotTaken("ext.sample.legend".into())),
        "one legend per extension"
    );
    assert!(!points.is_empty());

    let mut points = ExtensionPoints::new(id("sample"));
    points
        .canvas_legend
        .add("ext.sample.review")
        .expect("added");
    points.canvas_marks.add("ext.sample.review").expect("added");
    assert_eq!(
        points.first_error(),
        Some(RegisterError::Duplicate("ext.sample.review".into())),
        "a mark layer's key is not the legend's"
    );
}

#[test]
fn set_replaces_and_clear_and_clear_all_remove_the_legend() {
    let mut points = ExtensionPoints::new(id("sample"));
    let slot = points
        .canvas_legend
        .add("ext.sample.legend")
        .expect("added");
    let legends: &mut CanvasLegends = &mut points.canvas_legend;
    let doc_key = |path: &Path| path.display().to_string();
    let (a, b) = (Path::new("/p/a.snxsch"), Path::new("/p/b.snxpcb"));
    let apply = |legends: &mut CanvasLegends, message| {
        let (key, change) = change(message);
        assert!(legends.apply(key, &change, &doc_key));
    };
    apply(legends, slot.set(a, legend(MarkTone::Info)));
    apply(legends, slot.set(b, legend(MarkTone::Warning)));
    apply(legends, slot.set(a, legend(MarkTone::Success)));
    assert_eq!(
        legends.on(a, &doc_key),
        Some(&legend(MarkTone::Success)),
        "replaced"
    );
    apply(legends, slot.clear(a));
    assert_eq!(legends.on(a, &doc_key), None);
    assert_eq!(
        legends.on(b, &doc_key),
        Some(&legend(MarkTone::Warning)),
        "another document keeps its legend"
    );
    apply(legends, slot.clear_all());
    assert_eq!(legends.on(b, &doc_key), None);
    assert!(!legends.apply("ext.sample.other", &LegendChanged::AllCleared, &doc_key));
}

#[test]
fn a_legend_follows_a_moved_document_and_goes_with_a_dropped_one() {
    let mut points = ExtensionPoints::new(id("sample"));
    let slot = points
        .canvas_legend
        .add("ext.sample.legend")
        .expect("added");
    let legends: &mut CanvasLegends = &mut points.canvas_legend;
    let doc_key = |path: &Path| path.display().to_string().to_lowercase();
    let (key, set) = change(slot.set(Path::new("/p/A.snxsch"), legend(MarkTone::Info)));
    assert!(legends.apply(key, &set, &doc_key));
    assert!(
        legends.on(Path::new("/p/a.snxsch"), &doc_key).is_some(),
        "one key for both spellings"
    );
    legends.move_document(Path::new("/p/a.snxsch"), Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(legends.on(Path::new("/p/a.snxsch"), &doc_key), None);
    assert!(legends.on(Path::new("/p/b.snxsch"), &doc_key).is_some());
    legends.drop_document(Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(legends.on(Path::new("/p/b.snxsch"), &doc_key), None);
}

/// An extension with a legend slot; the test keeps the slot's handle.
struct Legendary {
    name: &'static str,
    key: &'static str,
    slot: Arc<Mutex<Option<CanvasLegendSlot>>>,
}

impl Extension for Legendary {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let slot = points.canvas_legend.add(self.key).expect("the slot");
        *self.slot.lock().expect("slot") = Some(slot);
    }
}

fn legendary(
    name: &'static str,
    key: &'static str,
) -> (Box<dyn Extension>, Arc<Mutex<Option<CanvasLegendSlot>>>) {
    let slot = Arc::new(Mutex::new(None));
    let extension = Legendary {
        name,
        key,
        slot: Arc::clone(&slot),
    };
    (Box::new(extension), slot)
}

#[test]
fn an_extension_turned_off_loses_its_legend_and_no_other() {
    let (alpha, alpha_slot) = legendary("alpha", "ext.alpha.legend");
    let (beta, beta_slot) = legendary("beta", "ext.beta.legend");
    let mut host = ExtensionHost::install(vec![alpha, beta]).expect("installs");
    let doc_key = |path: &Path| path.display().to_string();
    let sheet = Path::new("/p/a.snxsch");
    for slot in [&alpha_slot, &beta_slot] {
        let slot = slot.lock().expect("slot").clone().expect("registered");
        let Message::Extension(message) = slot.set(sheet, legend(MarkTone::Info)) else {
            panic!("an extension message");
        };
        let _ = host.route(message, &doc_key);
    }
    assert_eq!(
        host.canvas_legends_on(sheet, &doc_key).count(),
        2,
        "one each"
    );

    assert!(host.extension_stopped(&id("alpha")));
    assert_eq!(
        host.canvas_legends_on(sheet, &doc_key).count(),
        1,
        "only the other extension's legend is left"
    );
}
