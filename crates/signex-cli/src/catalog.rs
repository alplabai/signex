//! `signex-cli commands --json` (#1923): the command catalog with what each
//! command takes and whether a headless run can use it.

use serde_json::{Value, json};
use signex_app::extension::ExtensionHost;
use signex_app::headless::InstalledCommands;
use signex_commands::capability::capability_of;
use signex_commands::catalog::{CommandMetadata, ids_take_designators, ids_take_item_refs};

fn entry(command: &CommandMetadata, label: String) -> Value {
    let operands: Vec<Value> = command
        .operands
        .iter()
        .map(|operand| {
            let mut listed = json!({
                "name": operand.name,
                "kind": operand.kind.name(),
                "required": operand.required,
                "unit": operand.kind.unit(),
            });
            // A board footprint list names each footprint by uuid or designator;
            // an item list also takes pad references (#4107).
            let named = ids_take_designators(command.id) || ids_take_item_refs(command.id);
            if operand.name == "ids" && named {
                listed["designators"] = json!(true);
            }
            listed
        })
        .collect();
    let mut entry = json!({
        "id": command.id,
        "category": command.category,
        "label": label,
        "capability": capability_of(command),
        "headless": if command.window_only_refusal().is_some() { "gui_only" } else { "runnable" },
        // #3686: writes the person's own config; a run needs `save` for it.
        "writes_user_config": command.flags.writes_user_config,
        "operands": operands,
    });
    if let Some(reason) = command.window_only_refusal() {
        entry["reason"] = json!(reason);
    }
    entry
}

/// Every command this binary installs, in catalog order: the installed
/// registry's rows, made with no app and no window. `signex-cli` installs no
/// extension yet (#3867).
///
/// # Errors
///
/// The id registered twice.
pub fn catalog_json() -> Result<Value, String> {
    ExtensionHost::install(Vec::new())
        .and_then(InstalledCommands::of)
        .map(|installed| listing(&installed))
        .map_err(|error| error.to_string())
}

/// The listing of what `installed` holds, in its order.
fn listing(installed: &InstalledCommands) -> Value {
    let commands: Vec<Value> = installed
        .rows()
        .map(|row| entry(row, installed.label_en_us(row)))
        .collect();
    json!({ "commands": commands })
}

#[cfg(test)]
mod extension_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use signex_commands::catalog::{HeadlessUse, all_command_ids, metadata_for_str};

    fn find<'a>(catalog: &'a Value, id: &str) -> &'a Value {
        catalog["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|command| command["id"] == id)
            .unwrap_or_else(|| panic!("{id} is not listed"))
    }

    #[test]
    fn every_catalog_command_is_listed_once_with_its_capability() {
        let catalog = catalog_json().expect("each id once");
        let listed = catalog["commands"].as_array().unwrap();
        assert_eq!(listed.len(), all_command_ids().count());
        for command in listed {
            assert!(command["capability"].is_string(), "{command}");
            assert!(command["operands"].is_array(), "{command}");
            assert!(command["writes_user_config"].is_boolean(), "{command}");
        }
    }

    /// #3686: a row that writes the person's own config says so, and keeps
    /// its own capability; every other row says false.
    #[test]
    fn a_user_config_row_lists_the_flag_with_its_own_capability() {
        let catalog = catalog_json().expect("each id once");
        let delete = find(&catalog, "delete_layer_set");
        assert_eq!(delete["writes_user_config"], true);
        assert_eq!(delete["capability"], "read");
        assert_eq!(
            find(&catalog, "project_save_checklist_template")["writes_user_config"],
            true
        );
        assert_eq!(
            find(&catalog, "save_layer_set")["writes_user_config"],
            false
        );
        assert_eq!(find(&catalog, "route_options")["writes_user_config"], false);
    }

    /// A board footprint list says it takes designators; another `ids` does
    /// not carry the flag.
    #[test]
    fn a_footprint_ids_list_is_listed_as_taking_designators() {
        let catalog = catalog_json().expect("each id once");
        let ids_of = |id: &str| {
            find(&catalog, id)["operands"]
                .as_array()
                .unwrap()
                .iter()
                .find(|operand| operand["name"] == "ids")
                .cloned()
                .unwrap_or_else(|| panic!("{id} has no ids"))
        };
        for &id in signex_commands::catalog::IDS_TAKE_DESIGNATORS {
            assert_eq!(ids_of(id)["designators"], true, "{id}");
            assert_eq!(ids_of(id)["kind"], "targets", "{id}");
        }
        assert!(ids_of("lock_board_items").get("designators").is_none());
    }

    #[test]
    fn a_runnable_command_lists_its_operands_and_a_gui_only_one_its_reason() {
        let catalog = catalog_json().expect("each id once");
        let label = find(&catalog, "place_net_label");
        assert_eq!(label["headless"], "runnable");
        assert_eq!(label["capability"], "edit");
        assert_eq!(
            label["operands"][0],
            json!({"name": "at", "kind": "point", "required": true, "unit": "mm"})
        );
        assert_eq!(label["operands"][2]["required"], false);
        assert!(label.get("reason").is_none());

        let gui = find(&catalog, "toggle_properties_panel");
        assert_eq!(gui["headless"], "gui_only");
        assert_eq!(
            gui["reason"],
            "`toggle_properties_panel` only works in a window"
        );
        // A command the catalog newly classified as window only (#2170).
        assert_eq!(find(&catalog, "open_erc_dialog")["headless"], "gui_only");
        assert_eq!(find(&catalog, "run_erc")["headless"], "runnable");
        assert_eq!(find(&catalog, "save_document")["capability"], "save");
    }

    /// #2944: the row writes run headless and need `library-write`, which a
    /// run holds only when it names it; the query that reads them needs `read`.
    #[test]
    fn the_library_row_writes_are_runnable_and_need_library_write() {
        let catalog = catalog_json().expect("each id once");
        for id in [
            "library_add_row",
            "library_set_row",
            "library_remove_row",
            "library_set_state",
            "library_set_part",
        ] {
            let command = find(&catalog, id);
            assert_eq!(command["headless"], "runnable", "{id}");
            assert_eq!(command["capability"], "library-write", "{id}");
            assert_eq!(command["operands"][0]["name"], "library", "{id}");
        }
        assert_eq!(find(&catalog, "query_library")["capability"], "read");
    }

    /// The `library` commands a headless run may run: each was reviewed to
    /// touch only the open libraries and the cache, never a library server
    /// or a distributor (#2938, #1297). The row writes of #2944 write an
    /// open local library through its adapter and need `library-write`. A
    /// new runnable `library` command fails
    /// [`no_network_command_is_runnable_headless`] until it is reviewed and
    /// listed here.
    const RUNNABLE_LIBRARY_COMMANDS: &[&str] = &[
        "query_library",
        "search_parts",
        "library_add_row",
        "library_set_row",
        "library_remove_row",
        "library_set_state",
        "library_set_part",
    ];

    /// No network and no launches: the `library` commands are the ones that
    /// could reach a library server, a distributor or a browser, and none is
    /// runnable unless reviewed as reading only what is open
    /// ([`RUNNABLE_LIBRARY_COMMANDS`]); a command of any category that may
    /// reach the network says so (`needs_network`) and is not runnable
    /// either.
    #[test]
    fn no_network_command_is_runnable_headless() {
        for id in all_command_ids() {
            let meta = metadata_for_str(id).unwrap();
            assert!(
                meta.category != "library"
                    || meta.is_gui_only()
                    || RUNNABLE_LIBRARY_COMMANDS.contains(&id),
                "{id} is a runnable library command: give it a capability check for the network"
            );
            assert!(
                !meta.needs_network || meta.is_gui_only(),
                "{id} may reach the network and is runnable: give it a capability check for the network"
            );
        }
        for id in RUNNABLE_LIBRARY_COMMANDS {
            let meta = metadata_for_str(id).unwrap();
            assert_eq!(meta.category, "library", "{id}");
            assert!(!meta.needs_network, "{id} reads only what is open");
        }
        for id in ["open_library_browser", "open_datasheet"] {
            assert!(
                metadata_for_str(id).unwrap().needs_network,
                "{id} reaches the network"
            );
        }
    }

    /// What the catalog refuses without a window and the listing agree for
    /// every command.
    #[test]
    fn the_listing_follows_what_needs_a_window() {
        let catalog = catalog_json().expect("each id once");
        for command in catalog["commands"].as_array().unwrap() {
            let id = command["id"].as_str().unwrap();
            let meta = metadata_for_str(id).unwrap();
            let window_only = meta.headless_use() == Some(HeadlessUse::WindowOnly);
            assert_eq!(command["headless"] == "gui_only", window_only, "{id}");
            assert_eq!(
                command.get("reason").and_then(Value::as_str),
                meta.window_only_refusal().as_deref(),
                "{id}"
            );
        }
    }
}
