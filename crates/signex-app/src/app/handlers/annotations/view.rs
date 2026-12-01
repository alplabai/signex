//! The rows the panel draws: the scan under the filters.

use std::collections::BTreeSet;

use signex_notebook::newest_first;

use crate::panels::annotations::{
    Annotation, AnnotationKind, AnnotationRow, AnnotationsState, AnnotationsView, FileGroup,
    IsoDate, KindChip, NotebookFile, PartIndex, PlacedGroup, PlacedKey, PlacedRow, RefChip,
    Reference, RowKey, record_fields,
};

/// The rows the panel draws: the scan under the filters, each file's rows
/// newest first, with the kind counts and the filter choices.
pub(crate) fn build_view(state: &AnnotationsState, today: IsoDate) -> AnnotationsView {
    let filter = &state.filter;
    let mut view = AnnotationsView {
        status: state.status,
        query: filter.query.clone(),
        part: filter.part.clone(),
        status_filter: filter.status,
        date: filter.date,
        ..AnnotationsView::default()
    };
    add_placed(&mut view, state);
    let Some(scan) = state.scan.as_deref() else {
        return view;
    };
    let mut counts = [0u32; AnnotationKind::ALL.len()];
    let (mut parts, mut statuses) = (BTreeSet::new(), BTreeSet::new());
    for annotation in scan.files.iter().flat_map(|f| &f.annotations) {
        view.total += 1;
        counts[kind_index(annotation.kind)] += 1;
        parts.extend(
            annotation
                .references
                .iter()
                .filter_map(Reference::component),
        );
        statuses.extend(annotation.status);
    }
    view.files = scan.files.len();
    view.parts = parts.into_iter().map(str::to_string).collect();
    view.statuses = statuses.into_iter().collect();
    view.kinds = AnnotationKind::ALL
        .iter()
        .map(|&kind| KindChip {
            kind,
            count: counts[kind_index(kind)],
            on: !filter.hidden_kinds.contains(&kind),
        })
        .collect();
    // Blocks cite each other across files: a chapter's Issue `from:` a
    // Measurement of another.
    let everything: Vec<Annotation> = scan
        .files
        .iter()
        .flat_map(|f| f.annotations.iter().cloned())
        .collect();
    let links = signex_notebook::links(&everything);
    for file in &scan.files {
        let mut shown: Vec<&Annotation> = file
            .annotations
            .iter()
            .filter(|a| filter.shows(a, today))
            .collect();
        if shown.is_empty() {
            continue;
        }
        shown.sort_by(|a, b| newest_first(a, b));
        let rows: Vec<AnnotationRow> = shown
            .into_iter()
            .map(|a| {
                let place = RowPlace {
                    file,
                    parts: scan.parts.as_ref(),
                    expanded: state.expanded.as_ref(),
                    links: &links,
                };
                row_of(&place, a)
            })
            .collect();
        view.shown += rows.len();
        view.groups.push(FileGroup {
            label: file.label.clone(),
            rows,
        });
    }
    view
}

/// The notes placed on sheets and boards the filters keep, one group per
/// sheet or board that has any, in the read's order (sheets, then boards).
fn add_placed(view: &mut AnnotationsView, state: &AnnotationsState) {
    for document in state.placed.iter() {
        view.placed_total += document.notes.len();
        let rows: Vec<PlacedRow> = document
            .notes
            .iter()
            .filter(|note| state.filter.shows_design_note(note))
            .map(|note| PlacedRow {
                key: PlacedKey {
                    document: document.path.clone(),
                    kind: note.kind,
                    object: note.object,
                },
                title: note.title.clone(),
                snippet: note.snippet.clone(),
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        view.placed_shown += rows.len();
        view.placed.push(PlacedGroup {
            label: document.label.clone(),
            kind: document.kind,
            rows,
        });
    }
}

fn kind_index(kind: AnnotationKind) -> usize {
    AnnotationKind::ALL
        .iter()
        .position(|&k| k == kind)
        .unwrap_or_default()
}

/// What a row is built against: its file, the design's parts, the expanded
/// row and every citation of the scan.
struct RowPlace<'a> {
    file: &'a NotebookFile,
    parts: Option<&'a PartIndex>,
    expanded: Option<&'a RowKey>,
    links: &'a [signex_notebook::Link],
}

fn row_of(place: &RowPlace<'_>, annotation: &Annotation) -> AnnotationRow {
    let (file, parts, expanded) = (place.file, place.parts, place.expanded);
    let cited: Vec<_> = annotation.id.as_ref().map_or_else(Vec::new, |id| {
        place
            .links
            .iter()
            .filter(|link| &link.to == id)
            .map(|link| (link.citation, link.by.clone()))
            .collect()
    });
    let key = RowKey {
        file: file.path.clone(),
        line: annotation.line,
    };
    let chips = annotation
        .references
        .iter()
        .map(|reference| RefChip {
            reference: reference.clone(),
            label: reference.name(),
            gone: reference
                .component()
                .zip(parts)
                .is_some_and(|(part, parts)| !parts.contains_key(part)),
        })
        .collect();
    let jump = annotation
        .references
        .iter()
        .find(|r| r.component().is_some())
        .or_else(|| annotation.references.first())
        .cloned();
    AnnotationRow {
        expanded: expanded == Some(&key),
        key,
        kind: annotation.kind,
        id: annotation.id.as_ref().map(ToString::to_string),
        title: annotation.title.clone(),
        snippet: annotation.snippet.clone(),
        chips,
        status: annotation.status,
        verdict: annotation.record.verdict(),
        fields: record_fields(annotation, &cited),
        date: annotation.date,
        source: annotation.source.clone(),
        file_name: file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        line: annotation.line,
        jump,
        in_notebook_file: super::notebook::is_main_notebook_file(file),
    }
}
