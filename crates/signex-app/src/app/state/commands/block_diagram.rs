//! The `block_*` edits of a block diagram (#2796): each reads its operands
//! into the same [`DiagramEdit`] the tab builds, and the run answers what it
//! made or changed.

use std::path::PathBuf;

use signex_commands::DocumentTarget;
use signex_types::block_diagram::{
    Block, BlockDiagram, BlockFields, BlockPatch, BlockShape, Endpoint, Interface, PortDirection,
    PortSide,
};
use signex_types::schematic::Point;
use signex_types::theme::Color;
use uuid::Uuid;

use super::{CommandCall, CommandPlan, DiagramPlan, PlanRefusal, targets};
use crate::app::core::block_diagram_edit::DiagramEdit;
use crate::app::core::block_diagram_fields::{parse_mm, parse_rails, parse_specs};
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// The spacing of ports placed without an offset, mm.
const PORT_PITCH_MM: f64 = 5.0;

impl From<Refusal> for PlanRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NotOpen { .. } => Self::DiagramNotOpen(refusal.translatable()),
            _ => Self::Named(refusal.translatable()),
        }
    }
}

impl DocumentState {
    /// `block_add document= name= [at= size= function= note= shape= color=
    /// group= rails= specs=]`. Without `at` the block goes right of the
    /// others.
    pub(super) fn plan_block_add(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |diagram| {
            let name = required_text(operands, "name")?;
            let patch = block_patch(operands)?;
            let at = (patch.position).unwrap_or_else(|| diagram.next_free_position());
            let mut fields = BlockFields::named(name, at);
            fields.function = patch.function.unwrap_or_default();
            fields.note = patch.note.unwrap_or_default();
            fields.shape = patch.shape.unwrap_or_default();
            fields.width_mm = patch.width_mm.unwrap_or(fields.width_mm);
            fields.height_mm = patch.height_mm.unwrap_or(fields.height_mm);
            fields.color = patch.color.flatten();
            fields.group = patch.group.flatten();
            fields.rails = patch.rails.unwrap_or_default();
            fields.specs = patch.specs.unwrap_or_default();
            Ok(DiagramEdit::AddBlock(fields))
        })
    }

    /// `block_set document= id= [name= at= size= function= note= shape=
    /// color= group= rails= specs= clear=]`.
    pub(super) fn plan_block_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            let id = id_of(operands, "id")?;
            let mut patch = block_patch(operands)?;
            for field in clears(operands, &["color", "group"])? {
                if field == "color" {
                    patch.color = Some(None);
                } else {
                    patch.group = Some(None);
                }
            }
            Ok(DiagramEdit::SetBlock(id, patch))
        })
    }

    /// `block_remove document= id=`: the block, its ports and its
    /// connections.
    pub(super) fn plan_block_remove(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            id_of(operands, "id").map(DiagramEdit::RemoveBlock)
        })
    }

    /// `block_port_add document= block= name= [side= offset= direction=]`.
    pub(super) fn plan_block_port_add(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |diagram| added_port(diagram, operands))
    }

    /// `block_port_remove document= id=`: the port and its connections.
    pub(super) fn plan_block_port_remove(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            id_of(operands, "id").map(DiagramEdit::RemovePort)
        })
    }

    /// `block_link document= from= to= [interface= label=]`.
    pub(super) fn plan_block_link(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |diagram| {
            Ok(DiagramEdit::Connect {
                from: endpoint(diagram, operands, "from")?,
                to: endpoint(diagram, operands, "to")?,
                interface: text(operands, "interface")
                    .map_or(Interface::Signal, Interface::from_token),
                label: text(operands, "label").unwrap_or_default().to_string(),
            })
        })
    }

    /// `block_link_set document= id= [interface= label=]`.
    pub(super) fn plan_block_link_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            Ok(DiagramEdit::SetConnection {
                id: id_of(operands, "id")?,
                interface: text(operands, "interface").map(Interface::from_token),
                label: text(operands, "label").map(str::to_string),
            })
        })
    }

    /// `block_unlink document= id=`: the connection.
    pub(super) fn plan_block_unlink(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            id_of(operands, "id").map(DiagramEdit::Disconnect)
        })
    }

    /// `block_group document= name= [ids= color=]`.
    pub(super) fn plan_block_group(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            Ok(DiagramEdit::AddGroup {
                name: required_text(operands, "name")?.to_string(),
                color: color(operands),
                blocks: targets(operands).to_vec(),
            })
        })
    }

    /// `block_group_set document= id= [name= color= clear=]`.
    pub(super) fn plan_block_group_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            let cleared = !clears(operands, &["color"])?.is_empty();
            Ok(DiagramEdit::SetGroup {
                id: id_of(operands, "id")?,
                name: text(operands, "name").map(str::to_string),
                color: if cleared {
                    Some(None)
                } else {
                    color(operands).map(Some)
                },
            })
        })
    }

    /// `block_ungroup document= id=`: the group; its blocks stay.
    pub(super) fn plan_block_ungroup(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_diagram(call, operands, |_| {
            id_of(operands, "id").map(DiagramEdit::RemoveGroup)
        })
    }

    /// The plan of the edit `edit` reads for the diagram the call names. The
    /// diagram is looked up before any other operand is read.
    fn plan_diagram(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        edit: impl FnOnce(&BlockDiagram) -> Result<DiagramEdit, Refusal>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(OperandValue::Document(target)) = operands.get("document") else {
            return Err(Refusal::NoDocument.into());
        };
        let path = self.diagram_named(target, call.target.as_ref().ok())?;
        let editor = (self.block_diagrams.editors.get(&path)).ok_or_else(|| Refusal::NotOpen {
            file: target.to_string(),
        })?;
        let edit = Box::new(edit(&editor.diagram)?);
        Ok(CommandPlan::Diagram(DiagramPlan {
            diagram: path,
            edit,
        }))
    }

    /// The path of the open diagram `target` names; `entry` is what it
    /// resolved to, if anything.
    pub(crate) fn diagram_named(
        &self,
        target: &DocumentTarget,
        entry: Option<&DocumentEntry>,
    ) -> Result<PathBuf, Refusal> {
        let entry = entry.ok_or_else(|| Refusal::NotOpen {
            file: target.to_string(),
        })?;
        if entry.kind != DocumentKind::BlockDiagram {
            return Err(Refusal::NotADiagram {
                name: entry.name.clone(),
                kind: entry.kind.as_str(),
            });
        }
        (entry.path.clone())
            .filter(|path| self.block_diagrams.editors.contains_key(path))
            .ok_or_else(|| Refusal::NotOpen {
                file: entry.name.clone(),
            })
    }
}

/// Where the next port on `side` of `block` goes when none is given: one
/// pitch past the ports already on that side.
pub(crate) fn next_port_offset(block: &Block, side: PortSide) -> f64 {
    let count = block.ports.iter().filter(|p| p.side == side).count();
    PORT_PITCH_MM * (count as f64 + 1.0)
}

fn added_port(diagram: &BlockDiagram, operands: &OperandValues) -> Result<DiagramEdit, Refusal> {
    let block = id_of(operands, "block")?;
    let name = required_text(operands, "name")?.to_string();
    let side = match text(operands, "side") {
        Some(t) => PortSide::from_token(t.trim()).ok_or_else(|| Refusal::BadSide {
            text: t.to_string(),
        })?,
        None => PortSide::Left,
    };
    let direction = match text(operands, "direction") {
        Some(t) => PortDirection::from_token(t.trim()).ok_or_else(|| Refusal::BadDirection {
            text: t.to_string(),
        })?,
        None => PortDirection::Bidirectional,
    };
    let offset_mm = match text(operands, "offset") {
        Some(t) => parse_mm(t)?,
        None => diagram
            .block(block)
            .map_or(0.0, |b| next_port_offset(b, side)),
    };
    Ok(DiagramEdit::AddPort {
        block,
        name,
        side,
        offset_mm,
        direction,
    })
}

/// The end a `from` or `to` operand names: a block, or a port with its
/// block.
fn endpoint(
    diagram: &BlockDiagram,
    operands: &OperandValues,
    name: &'static str,
) -> Result<Endpoint, Refusal> {
    let id = id_of(operands, name)?;
    if diagram.block(id).is_some() {
        return Ok(Endpoint {
            block: id,
            port: None,
        });
    }
    diagram
        .blocks
        .iter()
        .find(|b| b.port(id).is_some())
        .map(|b| Endpoint {
            block: b.id,
            port: Some(id),
        })
        .ok_or_else(|| Refusal::NoEnd {
            text: id.to_string(),
        })
}

/// The block properties `block_add` and `block_set` share, as a patch.
fn block_patch(operands: &OperandValues) -> Result<BlockPatch, Refusal> {
    let size = point(operands, "size")?;
    let group = text(operands, "group")
        .map(|t| parse_id(t, "group"))
        .transpose()?;
    Ok(BlockPatch {
        name: text(operands, "name").map(str::to_string),
        function: text(operands, "function").map(str::to_string),
        note: text(operands, "note").map(str::to_string),
        shape: shape(operands)?,
        position: point(operands, "at")?,
        width_mm: size.map(|s| s.x),
        height_mm: size.map(|s| s.y),
        color: color(operands).map(Some),
        group: group.map(Some),
        rails: text(operands, "rails").map(parse_rails),
        specs: text(operands, "specs").map(parse_specs).transpose()?,
    })
}

fn required_text<'a>(operands: &'a OperandValues, name: &'static str) -> Result<&'a str, Refusal> {
    text(operands, name).ok_or(Refusal::Needs { operand: name })
}

fn id_of(operands: &OperandValues, name: &'static str) -> Result<Uuid, Refusal> {
    parse_id(required_text(operands, name)?, name)
}

fn point(operands: &OperandValues, name: &'static str) -> Result<Option<Point>, Refusal> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Ok(Some(Point::new(*x, *y))),
        Some(OperandValue::PinRef { .. }) => Err(Refusal::PinPoint { operand: name }),
        _ => Ok(None),
    }
}

fn color(operands: &OperandValues) -> Option<Color> {
    match operands.get("color") {
        Some(OperandValue::Color(r, g, b)) => Some(Color::new(*r, *g, *b, 255)),
        _ => None,
    }
}

fn shape(operands: &OperandValues) -> Result<Option<BlockShape>, Refusal> {
    let Some(t) = text(operands, "shape") else {
        return Ok(None);
    };
    BlockShape::from_token(t.trim())
        .map(Some)
        .ok_or_else(|| Refusal::BadShape {
            text: t.to_string(),
        })
}

/// The fields `clear` names, each one of `allowed`.
fn clears<'a>(operands: &'a OperandValues, allowed: &[&str]) -> Result<Vec<&'a str>, Refusal> {
    let names = text(operands, "clear").unwrap_or_default().split(',');
    let names: Vec<&str> = names.map(str::trim).filter(|n| !n.is_empty()).collect();
    match names.iter().find(|name| !allowed.contains(*name)) {
        Some(name) => Err(Refusal::BadClear {
            text: name.to_string(),
        }),
        None => Ok(names),
    }
}

/// The text of the operand `operand` as the id of an object.
fn parse_id(text: &str, operand: &'static str) -> Result<Uuid, Refusal> {
    Uuid::parse_str(text.trim()).map_err(|_| Refusal::BadId {
        operand,
        text: text.to_string(),
    })
}
