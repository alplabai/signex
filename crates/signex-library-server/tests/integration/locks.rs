//! Edit locks (#3411) on in-memory SQLite. The scenarios live in
//! `lock_scenarios.rs`; `tests/integration_db.rs` runs the same ones on
//! Postgres (see the header of that file for how).

use signex_library_server::db::AppState;

use crate::lock_scenarios as s;

async fn fresh_state() -> AppState {
    let state = AppState::new_sqlite_memory()
        .await
        .expect("sqlite memory state");
    state.migrate().await.expect("migrations apply");
    state
}

#[tokio::test]
async fn acquire_names_the_holder_and_refuses_another_user() {
    s::acquire_names_the_holder_and_refuses_another_user(fresh_state().await).await;
}

#[tokio::test]
async fn a_holder_named_by_the_client_is_ignored() {
    s::a_holder_named_by_the_client_is_ignored(fresh_state().await).await;
}

#[tokio::test]
async fn another_users_write_is_refused_and_the_holder_writes() {
    s::another_users_write_is_refused_and_the_holder_writes(fresh_state().await).await;
}

#[tokio::test]
async fn a_primitive_lock_uses_the_same_rules() {
    s::a_primitive_lock_uses_the_same_rules(fresh_state().await).await;
}

#[tokio::test]
async fn an_expired_lock_lets_another_user_in() {
    s::an_expired_lock_lets_another_user_in(fresh_state().await).await;
}

#[tokio::test]
async fn a_lock_lapses_on_the_server_clock() {
    s::a_lock_lapses_on_the_server_clock(fresh_state().await).await;
}

#[tokio::test]
async fn a_heartbeat_extends_the_lock() {
    s::a_heartbeat_extends_the_lock(fresh_state().await).await;
}

#[tokio::test]
async fn only_the_holder_with_the_lock_id_can_release() {
    s::only_the_holder_with_the_lock_id_can_release(fresh_state().await).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_acquires_have_one_winner() {
    s::concurrent_acquires_have_one_winner(fresh_state().await).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_acquires_by_one_user_never_pass_the_cap() {
    s::concurrent_acquires_by_one_user_never_pass_the_cap(fresh_state().await).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_racing_an_acquire_never_lands_under_a_live_lock() {
    s::a_write_racing_an_acquire_never_lands_under_a_live_lock(fresh_state().await).await;
}

#[tokio::test]
async fn locks_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("locks.db").display());
    s::locks_survive_a_restart(&url).await;
}

#[tokio::test]
async fn the_legacy_shared_token_is_one_identity() {
    s::the_legacy_shared_token_is_one_identity(fresh_state().await).await;
}

#[tokio::test]
async fn require_locks_refuses_a_write_without_a_lock() {
    s::require_locks_refuses_a_write_without_a_lock(fresh_state().await).await;
}

#[tokio::test]
async fn the_holders_name_never_reaches_anonymous_callers() {
    s::the_holders_name_never_reaches_anonymous_callers(fresh_state().await).await;
}

#[tokio::test]
async fn a_user_cannot_hold_more_than_the_cap() {
    s::a_user_cannot_hold_more_than_the_cap(fresh_state().await).await;
}

#[tokio::test]
async fn a_save_can_release_the_lock_in_the_same_request() {
    s::a_save_can_release_the_lock_in_the_same_request(fresh_state().await).await;
}

#[tokio::test]
async fn deleting_a_row_removes_its_lock_and_a_missing_row_cannot_be_locked() {
    s::deleting_a_row_removes_its_lock_and_a_missing_row_cannot_be_locked(fresh_state().await)
        .await;
}

#[tokio::test]
async fn the_sweep_deletes_only_expired_locks() {
    s::the_sweep_deletes_only_expired_locks(fresh_state().await).await;
}

#[tokio::test]
async fn the_lock_list_has_the_live_locks_of_one_library() {
    s::the_lock_list_has_the_live_locks_of_one_library(fresh_state().await).await;
}

#[tokio::test]
async fn the_lock_list_is_for_signed_in_members_only() {
    s::the_lock_list_is_for_signed_in_members_only(fresh_state().await).await;
}
