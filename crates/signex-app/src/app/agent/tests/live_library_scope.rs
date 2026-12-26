//! #3580: the library scope over a real Unix socket. Projects A and B are
//! open with their libraries mounted; a client's lines naming a document of A
//! reach A's library and are refused B's with the rule, and what the
//! refusal says is the same for a library that does not exist. (Unix only.)

use serde_json::json;
use tokio::io::BufReader;
use tokio::net::UnixStream;
use uuid::Uuid;

use super::library_scope::{RULE, doc, two_projects};
use super::line;
use super::live::{ask, runtime, scratch, start};

#[test]
fn over_the_socket_a_run_reaches_only_its_documents_projects_libraries() {
    let root = scratch();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    // The socket's request sets the flag for its own length.
    app.agent.serving = false;
    app.agent.use_lease_in(root.path().join("run"), Vec::new());
    app.agent.endpoint = None;
    let config = app
        .agent
        .listener_config(true)
        .expect("agent connections are on");
    let sheet = doc(a.path());
    let missing = Uuid::now_v7();
    let rt = runtime();
    rt.block_on(async {
        let (server, mut messages, socket) = start(&mut app, &config).await;
        let mut client = BufReader::new(UnixStream::connect(&socket).await.unwrap());

        let own = line(
            &app,
            "query_library",
            json!({"library": id_a.to_string(), "document": sheet}),
        );
        let reply = ask(&mut app, &mut messages, &mut client, &own).await;
        assert_eq!(reply["status"], "answered", "{reply}");
        assert_eq!(reply["data"]["library"]["id"], id_a.to_string());

        let mut said = Vec::new();
        for library in [id_b, missing] {
            let request = line(
                &app,
                "query_library",
                json!({"library": library.to_string(), "document": sheet}),
            );
            let reply = ask(&mut app, &mut messages, &mut client, &request).await;
            let text = reply.to_string();
            assert!(text.contains(RULE), "{text}");
            assert!(!text.contains(&b.path().display().to_string()), "{text}");
            said.push(text.replace(&library.to_string(), "<library>"));
        }
        assert_eq!(said.len(), 2);
        assert_eq!(said[0], said[1], "B and a missing library differ");
        assert!(!app.agent.serving, "the flag is the request's alone");
        server.abort();
    });
}
