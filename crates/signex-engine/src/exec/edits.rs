//! `Engine::exec_edits` — see `exec/mod.rs`.

use crate::*;

impl Engine {
    /// Write the `locked` flag of a wire, label, text note or drawing (#1573);
    /// a missing item, another kind or an unchanged value is a no-op that
    /// records no history entry.
    fn set_item_locked(
        &mut self,
        before: SchematicSheet,
        item: signex_types::schematic::SelectedItem,
        locked: bool,
    ) -> Result<CommandResult, EngineError> {
        use signex_types::schematic::SelectedKind;
        let doc = &mut self.document;
        let slot: Option<&mut bool> = match item.kind {
            SelectedKind::Wire => doc
                .wires
                .iter_mut()
                .find(|w| w.uuid == item.uuid)
                .map(|w| &mut w.locked),
            SelectedKind::Label => doc
                .labels
                .iter_mut()
                .find(|l| l.uuid == item.uuid)
                .map(|l| &mut l.locked),
            SelectedKind::TextNote => doc
                .text_notes
                .iter_mut()
                .find(|n| n.uuid == item.uuid)
                .map(|n| &mut n.locked),
            SelectedKind::HarnessConnector => {
                doc.harness.connector_mut(item.uuid).map(|c| &mut c.locked)
            }
            SelectedKind::HarnessWire => doc.harness.wire_mut(item.uuid).map(|w| &mut w.locked),
            _ => None,
        };
        let changed = match slot {
            Some(slot) => std::mem::replace(slot, locked) != locked,
            None if item.kind == SelectedKind::Drawing => doc
                .drawings
                .iter_mut()
                .find(|d| d.uuid() == item.uuid)
                .is_some_and(|d| {
                    let differs = d.is_locked() != locked;
                    d.set_locked(locked);
                    differs
                }),
            None => false,
        };
        if !changed {
            return Ok(CommandResult::unchanged());
        }
        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::from_selected_kind(item.kind),
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }

    /// Write one boolean symbol flag; a missing symbol or an unchanged
    /// value is a no-op that records no history entry.
    fn set_symbol_flag(
        &mut self,
        before: SchematicSheet,
        symbol_id: uuid::Uuid,
        flag: impl Fn(&mut signex_types::schematic::Symbol) -> &mut bool,
        value: bool,
    ) -> Result<CommandResult, EngineError> {
        let changed = self
            .document
            .symbols
            .iter_mut()
            .find(|s| s.uuid == symbol_id)
            .map(|s| {
                let slot = flag(s);
                let differs = *slot != value;
                *slot = value;
                differs
            })
            .unwrap_or(false);

        if !changed {
            return Ok(CommandResult::unchanged());
        }

        let patch_pair = PatchPair {
            semantic: SemanticPatch::SymbolFieldsUpdated,
            document: DocumentPatch::SYMBOLS,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }

    fn set_wire_width(
        &mut self,
        before: SchematicSheet,
        wire_id: uuid::Uuid,
        width_mm: f64,
    ) -> Result<CommandResult, EngineError> {
        if !width_mm.is_finite() || width_mm < 0.0 {
            return Err(EngineError::InvalidWireWidth(width_mm));
        }
        let changed = self
            .document
            .wires
            .iter_mut()
            .find(|w| w.uuid == wire_id)
            .is_some_and(|w| {
                let differs = (w.stroke_width - width_mm).abs() > 1e-9;
                w.stroke_width = width_mm;
                differs
            });
        if !changed {
            return Ok(CommandResult::unchanged());
        }
        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::WIRES,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }

    fn set_wire_color(
        &mut self,
        before: SchematicSheet,
        wire_id: uuid::Uuid,
        color: Option<signex_types::theme::Color>,
    ) -> Result<CommandResult, EngineError> {
        let changed = self
            .document
            .wires
            .iter_mut()
            .find(|w| w.uuid == wire_id)
            .is_some_and(|w| {
                let differs = w.color != color;
                w.color = color;
                differs
            });
        if !changed {
            return Ok(CommandResult::unchanged());
        }
        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::WIRES,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }

    pub(crate) fn exec_edits(
        &mut self,
        before: SchematicSheet,
        cmd: Command,
    ) -> Result<CommandResult, EngineError> {
        match cmd {
            Command::ReplaceDocument { document } => {
                let document = self.checked_net_parameters(*document)?;
                self.document = document;

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::DocumentReplaced,
                    document: DocumentPatch::FULL,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateText { target, value } => {
                let document_patch = match target {
                    TextTarget::Label(_) => DocumentPatch::LABELS,
                    TextTarget::TextNote(_) => DocumentPatch::TEXT_NOTES,
                    TextTarget::SymbolReference(_) | TextTarget::SymbolValue(_) => {
                        DocumentPatch::SYMBOLS
                    }
                    TextTarget::SheetName(_)
                    | TextTarget::SheetFileName(_)
                    | TextTarget::SheetEntry(_) => return Err(EngineError::SheetTextNotEdited),
                };

                let changed = match target {
                    TextTarget::SheetName(_)
                    | TextTarget::SheetFileName(_)
                    | TextTarget::SheetEntry(_) => false,
                    TextTarget::Label(uuid) => self
                        .document
                        .labels
                        .iter_mut()
                        .find(|label| label.uuid == uuid)
                        .map(|label| {
                            if label.text == value {
                                false
                            } else {
                                label.text = value;
                                true
                            }
                        })
                        .unwrap_or(false),
                    TextTarget::TextNote(uuid) => {
                        let edited = self
                            .document
                            .text_notes
                            .iter_mut()
                            .find(|text_note| text_note.uuid == uuid)
                            .and_then(|text_note| {
                                if text_note.text == value {
                                    None
                                } else {
                                    text_note.text = value;
                                    Some(text_note.format)
                                }
                            });
                        // A rich note's source is written for this build's
                        // Typst (#3029).
                        if edited.is_some_and(|format| !format.is_plain()) {
                            self.document.record_typst_release();
                        }
                        edited.is_some()
                    }
                    TextTarget::SymbolReference(uuid) => self
                        .document
                        .symbols
                        .iter_mut()
                        .find(|symbol| symbol.uuid == uuid)
                        .map(|symbol| {
                            if symbol.reference == value {
                                false
                            } else {
                                symbol.reference = value;
                                true
                            }
                        })
                        .unwrap_or(false),
                    TextTarget::SymbolValue(uuid) => self
                        .document
                        .symbols
                        .iter_mut()
                        .find(|symbol| symbol.uuid == uuid)
                        .map(|symbol| {
                            if symbol.value == value {
                                false
                            } else {
                                symbol.value = value;
                                true
                            }
                        })
                        .unwrap_or(false),
                };

                // A committed label rename moves the net parameters even
                // when the commit itself leaves the text as typed (#3529).
                if self.is_committed_text(target) {
                    let text_patch = changed.then_some(document_patch);
                    return self.commit_typed_text(before, target, text_patch);
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                // A field expression naming the part follows its new
                // designator, in this same undo step (#1986).
                if let TextTarget::SymbolReference(_) = target {
                    signex_types::part_keys::follow_part_keys(
                        &mut self.document.symbols,
                        &before.symbols,
                    );
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::TextUpdated,
                    document: document_patch,
                };

                if self.is_typed_text(target) {
                    self.record_typed_text(before, patch_pair, target);
                } else {
                    self.record_history(before, patch_pair);
                }

                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateLabelProps {
                label_id,
                font_size_mm,
                justify,
                rotation_degrees,
            } => {
                let changed = self
                    .document
                    .labels
                    .iter_mut()
                    .find(|l| l.uuid == label_id)
                    .map(|l| {
                        let mut any = false;
                        if let Some(fs) = font_size_mm
                            && (l.font_size - fs).abs() > 1e-6
                        {
                            l.font_size = fs;
                            any = true;
                        }
                        if let Some(j) = justify
                            && l.justify != j
                        {
                            l.justify = j;
                            any = true;
                        }
                        if let Some(r) = rotation_degrees
                            && (l.rotation - r).abs() > 1e-6
                        {
                            l.rotation = r;
                            any = true;
                        }
                        any
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::LabelsMutated,
                    document: DocumentPatch::LABELS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSymbolRotation {
                symbol_id,
                rotation_degrees,
            } => {
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                    .map(|s| {
                        if (s.rotation - rotation_degrees).abs() < 1e-6 {
                            false
                        } else {
                            s.rotation = rotation_degrees;
                            true
                        }
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SelectionRotated,
                    document: DocumentPatch::SYMBOLS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSymbolLocked { symbol_id, locked } => {
                self.set_symbol_flag(before, symbol_id, |s| &mut s.locked, locked)
            }
            Command::SetItemLocked { item, locked } => self.set_item_locked(before, item, locked),
            Command::SetSymbolDnp { symbol_id, dnp } => {
                self.set_symbol_flag(before, symbol_id, |s| &mut s.dnp, dnp)
            }
            Command::SetSymbolFlag {
                symbol_id,
                flag,
                value,
            } => match flag {
                SymbolFlag::InBom => {
                    self.set_symbol_flag(before, symbol_id, |s| &mut s.in_bom, value)
                }
                SymbolFlag::OnBoard => {
                    self.set_symbol_flag(before, symbol_id, |s| &mut s.on_board, value)
                }
                SymbolFlag::NetTie => {
                    self.set_symbol_flag(before, symbol_id, |s| &mut s.net_tie, value)
                }
            },
            Command::SetWireWidth { wire_id, width_mm } => {
                self.set_wire_width(before, wire_id, width_mm)
            }
            Command::SetWireColor { wire_id, color } => self.set_wire_color(before, wire_id, color),
            Command::SetBusWidth { bus_id, width_mm } => {
                self.set_bus_width(before, bus_id, width_mm)
            }
            Command::SetBusColor { bus_id, color } => self.set_bus_color(before, bus_id, color),
            Command::SetSymbolBodyStyle {
                symbol_id,
                body_style,
            } => self.set_symbol_body_style(before, symbol_id, body_style),
            Command::UpdateSymbolTextSize {
                symbol_id,
                field,
                font_size_mm,
            } => {
                use command::SymbolTextField;
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                    .map(|s| {
                        let tp = match field {
                            SymbolTextField::Reference => s.ref_text.as_mut(),
                            SymbolTextField::Value => s.val_text.as_mut(),
                        };
                        if let Some(tp) = tp
                            && (tp.font_size - font_size_mm).abs() > 1e-6
                        {
                            tp.font_size = font_size_mm;
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateSymbolLibId {
                symbol_id,
                lib_id,
                body_ref,
            } => {
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                    .map(|s| {
                        if s.lib_id == lib_id && s.body_ref == body_ref {
                            false
                        } else {
                            s.lib_id = lib_id;
                            s.body_ref = body_ref;
                            true
                        }
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateSymbolFootprint {
                symbol_id,
                footprint,
            } => {
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|symbol| symbol.uuid == symbol_id)
                    .map(|symbol| {
                        if symbol.footprint == footprint {
                            false
                        } else {
                            symbol.footprint = footprint;
                            true
                        }
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSymbolFootprintBinding {
                symbol_id,
                footprint,
                binding,
            } => {
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|symbol| symbol.uuid == symbol_id)
                    .map(|symbol| {
                        let was = (symbol.footprint.clone(), symbol.library_stamp.clone());
                        symbol.apply_footprint_binding(&footprint, binding);
                        was != (symbol.footprint.clone(), symbol.library_stamp.clone())
                    })
                    .unwrap_or(false);
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSymbolField {
                symbol_id,
                key,
                value,
            } => {
                // Reject overwrites of reserved keys — those have their
                // own commands so ref/value/footprint moves stay tracked.
                if crate::is_reserved_symbol_key(&key) {
                    return Ok(CommandResult::unchanged());
                }
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                    .map(|symbol| {
                        if symbol.fields.get(&key) == Some(&value) {
                            false
                        } else {
                            symbol.fields.insert(key.clone(), value);
                            true
                        }
                    })
                    .unwrap_or(false);
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };
                self.record_field_edit(before, patch_pair, symbol_id, &key);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::RemoveSymbolField { symbol_id, key } => {
                if crate::is_reserved_symbol_key(&key) {
                    return Ok(CommandResult::unchanged());
                }
                let removed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                    .is_some_and(|symbol| {
                        let removed = symbol.fields.remove(&key).is_some();
                        if removed {
                            // Its text on the sheet goes with it (#4070).
                            symbol.set_field_text(&key, None);
                        }
                        removed
                    });
                if !removed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateSymbolFields {
                symbol_id,
                reference,
                value,
                footprint,
            } => {
                let changed = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|symbol| symbol.uuid == symbol_id)
                    .map(|symbol| {
                        let changed = symbol.reference != reference
                            || symbol.value != value
                            || symbol.footprint != footprint;

                        if changed {
                            symbol.reference = reference;
                            symbol.value = value;
                            symbol.footprint = footprint;
                        }

                        changed
                    })
                    .unwrap_or(false);

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };

                self.record_history(before, patch_pair);

                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetTextFontFamily {
                target,
                font_family,
            } => self.set_text_font_family(before, target, font_family),
            Command::SetTextStyle { target, style } => self.set_text_style(before, target, style),
            Command::SetSheetTextSize { target, size } => {
                self.set_sheet_text_size(before, target, size)
            }
            Command::SetSymbolDesignatorIn {
                symbol,
                placement,
                reference,
            } => self.set_symbol_designator_in(before, symbol, placement, reference),
            Command::SetSymbolFieldText {
                symbol_id,
                name,
                text,
            } => self.set_symbol_field_text(before, symbol_id, name, text),
            Command::SetSymbolTextProp {
                symbol_id,
                field,
                text,
            } => self.set_symbol_text_prop(before, symbol_id, field, text),
            Command::RenameSymbolField {
                symbol_id,
                from,
                to,
            } => self.rename_symbol_field(before, symbol_id, &from, &to),
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_sheet;

    fn engine_with_symbol() -> (Engine, uuid::Uuid) {
        let uuid = uuid::Uuid::now_v7();
        let mut sheet = test_sheet();
        sheet.symbols.push(signex_types::schematic::Symbol {
            uuid,
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            value: "10k".to_string(),
            position: signex_types::schematic::Point::new(0.0, 0.0),
            ..Default::default()
        });
        (Engine::new(sheet).unwrap(), uuid)
    }

    #[test]
    fn set_symbol_dnp_applies_and_one_undo_reverts() {
        let (mut engine, id) = engine_with_symbol();
        let r = engine
            .execute(Command::SetSymbolDnp {
                symbol_id: id,
                dnp: true,
            })
            .unwrap();
        assert!(r.changed);
        assert!(engine.document().symbols[0].dnp);
        assert!(!engine.document().symbols[0].locked);
        assert!(engine.undo().unwrap().is_some());
        assert!(!engine.document().symbols[0].dnp);
        assert!(!engine.can_undo());
    }

    #[test]
    fn set_symbol_locked_applies_and_one_undo_reverts() {
        let (mut engine, id) = engine_with_symbol();
        let r = engine
            .execute(Command::SetSymbolLocked {
                symbol_id: id,
                locked: true,
            })
            .unwrap();
        assert!(r.changed);
        assert!(engine.document().symbols[0].locked);
        assert!(!engine.document().symbols[0].dnp);
        assert!(engine.undo().unwrap().is_some());
        assert!(!engine.document().symbols[0].locked);
        assert!(!engine.can_undo());
    }

    #[test]
    fn set_symbol_net_tie_applies_and_one_undo_reverts() {
        let (mut engine, id) = engine_with_symbol();
        let r = engine
            .execute(Command::SetSymbolFlag {
                symbol_id: id,
                flag: SymbolFlag::NetTie,
                value: true,
            })
            .unwrap();
        assert!(r.changed);
        let symbol = &engine.document().symbols[0];
        assert!(symbol.net_tie);
        assert!(symbol.in_bom && symbol.on_board, "only the tie flag moves");
        assert!(engine.undo().unwrap().is_some());
        assert!(!engine.document().symbols[0].net_tie);
        assert!(!engine.can_undo());
    }

    #[test]
    fn unchanged_or_unknown_symbol_flag_records_no_history() {
        let (mut engine, id) = engine_with_symbol();
        let same = engine
            .execute(Command::SetSymbolDnp {
                symbol_id: id,
                dnp: false,
            })
            .unwrap();
        assert!(!same.changed);
        let missing = engine
            .execute(Command::SetSymbolLocked {
                symbol_id: uuid::Uuid::now_v7(),
                locked: true,
            })
            .unwrap();
        assert!(!missing.changed);
        assert!(!engine.can_undo());
    }
}
