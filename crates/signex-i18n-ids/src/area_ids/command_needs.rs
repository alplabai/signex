//! Ids of `locales/en-US/command_needs.ftl`: why a command has nothing to
//! act on, one per `Needs` reason (ADR-0006 slice 7).

define_ids! {
    COMMAND_NEEDS;
    COMMAND_NEEDS_PLANNED = "command-needs-planned";
    COMMAND_NEEDS_SAVE_TARGET = "command-needs-save-target";
    COMMAND_NEEDS_SAVE_AS_TARGET = "command-needs-save-as-target";
    COMMAND_NEEDS_PRINT_TARGET = "command-needs-print-target";
    COMMAND_NEEDS_DOCUMENT = "command-needs-document";
    COMMAND_NEEDS_UNDO = "command-needs-undo";
    COMMAND_NEEDS_REDO = "command-needs-redo";
    COMMAND_NEEDS_COPY_TARGET = "command-needs-copy-target";
    COMMAND_NEEDS_CUT_TARGET = "command-needs-cut-target";
    COMMAND_NEEDS_PASTE_TARGET = "command-needs-paste-target";
    COMMAND_NEEDS_SCHEMATIC_OR_PCB = "command-needs-schematic-or-pcb";
    COMMAND_NEEDS_DRAWING_SELECTION = "command-needs-drawing-selection";
    COMMAND_NEEDS_SELECTED_OBJECT = "command-needs-selected-object";
    COMMAND_NEEDS_SCHEMATIC = "command-needs-schematic";
    COMMAND_NEEDS_PARENT_SHEET = "command-needs-parent-sheet";
    COMMAND_NEEDS_DELETE_TARGET = "command-needs-delete-target";
    COMMAND_NEEDS_VERTEX_TARGET = "command-needs-vertex-target";
    COMMAND_NEEDS_DRAW_IN_PROGRESS = "command-needs-draw-in-progress";
    COMMAND_NEEDS_SHEETS = "command-needs-sheets";
    COMMAND_NEEDS_ACTIVE_SHEET = "command-needs-active-sheet";
    COMMAND_NEEDS_FOOTPRINT_EDITOR = "command-needs-footprint-editor";
    COMMAND_NEEDS_SYMBOL_EDITOR = "command-needs-symbol-editor";
    COMMAND_NEEDS_PCB = "command-needs-pcb";
    COMMAND_NEEDS_EDITABLE_PCB = "command-needs-editable-pcb";
    COMMAND_NEEDS_MEASURE_TARGET = "command-needs-measure-target";
    COMMAND_NEEDS_TURNED_PCB_VIEW = "command-needs-turned-pcb-view";
    COMMAND_NEEDS_TURN = "command-needs-turn";
    COMMAND_NEEDS_MOVE_SELECTION = "command-needs-move-selection";
    COMMAND_NEEDS_SIMILAR_SEED = "command-needs-similar-seed";
    COMMAND_NEEDS_UNLOCKED_FOOTPRINT = "command-needs-unlocked-footprint";
    COMMAND_NEEDS_PCB_SELECTION = "command-needs-pcb-selection";
    COMMAND_NEEDS_PAD_PAIR = "command-needs-pad-pair";
    COMMAND_NEEDS_REUSE_SOURCE = "command-needs-reuse-source";
    COMMAND_NEEDS_REUSE_ANCHOR = "command-needs-reuse-anchor";
    COMMAND_NEEDS_PROBE_TARGET = "command-needs-probe-target";
    COMMAND_NEEDS_PCB_SYNC = "command-needs-pcb-sync";
    COMMAND_NEEDS_OPEN_PROJECT = "command-needs-open-project";
    COMMAND_NEEDS_PCB_IN_PROJECT = "command-needs-pcb-in-project";
    COMMAND_NEEDS_LIBRARY = "command-needs-library";
    COMMAND_NEEDS_PROJECT_SHEET = "command-needs-project-sheet";
    COMMAND_NEEDS_TILEABLE_WINDOWS = "command-needs-tileable-windows";
    COMMAND_NEEDS_TILED = "command-needs-tiled";
    COMMAND_NEEDS_FULL_WINDOW_SURFACE = "command-needs-full-window-surface";
    COMMAND_NEEDS_UNSAVED_WORK = "command-needs-unsaved-work";
    // board-3d-keys-screenshot
    COMMAND_NEEDS_BOARD_3D_VIEW = "command-needs-board-3d-view";
    COMMAND_NEEDS_AGENT_PLAN_MODE = "command-needs-agent-plan-mode";
    COMMAND_NEEDS_AGENT_APPROVAL_WAITING = "command-needs-agent-approval-waiting";
    COMMAND_NEEDS_AGENT_APPROVAL_DENIED = "command-needs-agent-approval-denied";
    COMMAND_NEEDS_AGENT_APPROVAL_TIMED_OUT = "command-needs-agent-approval-timed-out";
    COMMAND_NEEDS_AGENT_APPROVAL_NO_DOCUMENT = "command-needs-agent-approval-no-document";
    COMMAND_NEEDS_AGENT_APPROVAL_CLOSED = "command-needs-agent-approval-closed";
    COMMAND_NEEDS_AGENT_BAD_MODE = "command-needs-agent-bad-mode";
    COMMAND_NEEDS_ADMISSION = "command-needs-admission";
    COMMAND_NEEDS_ADMISSION_ANSWER = "command-needs-admission-answer";
    COMMAND_NEEDS_BOARD_VIEW_NOT_SHOWN = "command-needs-board-view-not-shown";
    COMMAND_NEEDS_BOARD_VIEW_NOT_A_BOARD = "command-needs-board-view-not-a-board";
    COMMAND_NEEDS_DOCUMENTS_SHOWN = "command-needs-documents-shown";
    COMMAND_NEEDS_OWED_MOVE_DENIED = "command-needs-owed-move-denied";
    COMMAND_NEEDS_OWED_MOVE_CLOSED = "command-needs-owed-move-closed";
    COMMAND_NEEDS_OWED_MOVE_REJECTED = "command-needs-owed-move-rejected";
    COMMAND_NEEDS_NOTHING_TO_REORDER = "command-needs-nothing-to-reorder";
}
