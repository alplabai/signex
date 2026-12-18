use iced::Task;

use super::super::super::*;

impl Signex {
    /// The Place row that has no command id: the text tool. Every other
    /// Place row runs its command through `dispatch_command`.
    pub(super) fn handle_menu_placement_command(
        &mut self,
        msg: &MenuMessage,
    ) -> Option<Task<Message>> {
        handle_menu_placement_command(self, msg)
    }
}

fn handle_menu_placement_command(app: &mut Signex, msg: &MenuMessage) -> Option<Task<Message>> {
    let tool = match msg {
        MenuMessage::PlaceText => Tool::Text,
        _ => return None,
    };
    // Same path as the toolbar: buffer reset, cursor tag, ghost cleanup.
    Some(app.update(Message::Tool(ToolMessage::SelectTool(tool))))
}
