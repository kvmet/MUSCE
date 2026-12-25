use super::*;
use crate::accounts::AccountEffect;
use musce_auth::Account;
use musce_proto::ConnectionId;
use std::path::{Path, PathBuf};

async fn file_store(name: &str) -> (WorldStore, PathBuf) {
    let path =
        std::env::temp_dir().join(format!("musce-host-{name}-{}.sqlite", std::process::id()));
    let store = WorldStore::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    store.init().await.unwrap();
    store.accounts_init().await.unwrap();
    store.kv_init().await.unwrap();
    (store, path)
}

fn execute_sql(path: &Path, sql: &str) {
    let output = std::process::Command::new("sqlite3")
        .arg(path)
        .arg(sql)
        .output()
        .expect("sqlite3 CLI must be installed for malformed storage tests");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
#[ignore = "requires sqlite3 CLI to inject malformed rows"]
async fn account_lookup_failure_refuses_and_worker_serves_next_op() {
    let (store, path) = file_store("malformed-account").await;
    for username in ["malformed", "plaintext", "valid"] {
        let mut account = Account::new(username.parse().unwrap());
        account.credential = Some(musce_auth::Credential::hash("hunter2").unwrap());
        store.account_upsert(&account).await.unwrap();
    }
    execute_sql(
        &path,
        "UPDATE accounts SET caps = X'00' WHERE username = 'malformed';
         UPDATE accounts SET credential = 'hunter2' WHERE username = 'plaintext'",
    );
    assert!(
        store
            .account_by_username(&"malformed".parse().unwrap())
            .await
            .is_err()
    );
    let (op_tx, op_rx) = tokio::sync::mpsc::channel(8);
    let (outcome_tx, outcome_rx) = crossbeam_channel::unbounded();
    for username in ["malformed", "plaintext", "valid"] {
        op_tx
            .send(AccountOp::Authenticate {
                conn: ConnectionId(1),
                username: username.parse().unwrap(),
                password: "hunter2".into(),
                response: crate::accounts::AccountResponse::Event,
            })
            .await
            .unwrap();
    }
    drop(op_tx);
    account_task(
        store,
        Arc::new(CapRegistry::new()),
        |_| Ok(()),
        op_rx,
        outcome_tx,
    )
    .await;
    for _ in ["malformed", "plaintext"] {
        let refused = outcome_rx.try_recv().unwrap();
        assert!(matches!(
            refused.effect,
            AccountEffect::Authentication(None)
        ));
        assert_eq!(refused.line, "Authentication failed.");
    }
    let admitted = outcome_rx.try_recv().unwrap();
    assert!(matches!(
        admitted.effect,
        AccountEffect::Authentication(Some(_))
    ));
    assert!(admitted.line.contains("valid"));
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
#[ignore = "requires sqlite3 CLI to inject malformed rows"]
async fn cold_read_failure_reports_feedback_and_worker_serves_next_op() {
    let (store, path) = file_store("malformed-cold").await;
    execute_sql(
        &path,
        "INSERT INTO kv (key, value) VALUES ('malformed', 42)",
    );
    assert!(store.kv_get("malformed").await.is_err());
    let (cold_tx, cold_rx) = mpsc::channel(3);
    let (event_tx, mut event_rx) = tokio::sync::mpsc::channel(8);
    cold_tx
        .try_send(ColdOp::Read {
            key: "malformed".into(),
            conn: ConnectionId(1),
            kind: EventKind::Narration,
        })
        .unwrap();
    cold_tx
        .try_send(ColdOp::Write {
            key: "valid".into(),
            bytes: b"readable".to_vec(),
            conn: ConnectionId(1),
        })
        .unwrap();
    cold_tx
        .try_send(ColdOp::Read {
            key: "valid".into(),
            conn: ConnectionId(1),
            kind: EventKind::Narration,
        })
        .unwrap();
    drop(cold_tx);
    cold_task(store.clone(), cold_rx, event_tx, |bytes| {
        String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string())
    })
    .await;
    for (kind, text) in [
        (EventKind::Feedback, "The words swim and refuse to resolve."),
        (EventKind::Feedback, "You finish writing."),
        (EventKind::Narration, "readable"),
    ] {
        let musce_proto::Output::Server(musce_proto::ServerMsg::Event {
            kind: got_kind,
            text: got_text,
            node: None,
        }) = event_rx.recv().await.unwrap().output
        else {
            panic!("cold operation must return an event");
        };
        assert_eq!(got_kind, kind);
        assert_eq!(got_text, text);
    }
    assert_eq!(store.kv_get("valid").await.unwrap().unwrap(), b"readable");
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn app_mismatch_refuses_boot_before_registration_or_operator_creation() {
    let (store, path) = file_store("app-version").await;
    let mut world = World::new();
    let id = world.spawn(EntityBuilder::new()).unwrap();
    let original = store.for_app("example", 1).unwrap();
    original.save(&world.snapshot()).await.unwrap();
    drop(original);

    let _log = enable_operator_log();
    let (store, _) = file_store("app-version").await;
    let shutdown = Arc::new(AtomicBool::new(true));
    let mut app = test_app();
    app.register = |_| panic!("an incompatible app must not start");
    let error = run(
        store.clone().for_app("example", 2).unwrap(),
        Config::headless(),
        shutdown.clone(),
        app,
    )
    .await
    .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<musce_persistence::Error>(),
        Some(musce_persistence::Error::InvalidSnapshot(message)) if message.contains("example")
    ));
    assert!(!store.any_superuser().await.unwrap());

    let matching = store.for_app("example", 1).unwrap();
    run(matching.clone(), Config::headless(), shutdown, test_app())
        .await
        .unwrap();
    assert_eq!(matching.load().await.unwrap().entities[0].id, id);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
#[ignore = "requires sqlite3 CLI to inject malformed rows"]
async fn future_world_version_refuses_boot_before_operator_creation() {
    let (store, path) = file_store("future-version").await;
    let mut world = World::new();
    world.spawn(EntityBuilder::new()).unwrap();
    store.save(&world.snapshot()).await.unwrap();
    let future = SCHEMA_VERSION + 1;
    execute_sql(
        &path,
        &format!("UPDATE meta SET value = '{future}' WHERE key = 'schema_version'"),
    );
    let error = run(
        store.clone(),
        Config::headless(),
        Arc::new(AtomicBool::new(true)),
        test_app(),
    )
    .await
    .unwrap_err();
    assert!(
        error.to_string().contains("no persisted-world migration"),
        "{error}"
    );
    assert!(!store.any_superuser().await.unwrap());
    assert_eq!(store.load().await.unwrap().schema_version, future);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
#[ignore = "requires sqlite3 CLI to inject malformed rows"]
async fn bootstrap_refuses_invalid_authority_alongside_valid_superuser() {
    let (store, path) = file_store("malformed-authority").await;
    let mut valid = Account::new("valid".parse().unwrap());
    valid.su = true;
    store.account_upsert(&valid).await.unwrap();
    store
        .account_upsert(&Account::new("malformed".parse().unwrap()))
        .await
        .unwrap();
    execute_sql(
        &path,
        "UPDATE accounts SET su = 2 WHERE username = 'malformed'",
    );
    let mut app = test_app();
    app.seed = |_| panic!("invalid authority must refuse boot before game seed");
    let error = run(
        store.clone(),
        Config::headless(),
        Arc::new(AtomicBool::new(true)),
        app,
    )
    .await
    .unwrap_err();
    assert!(
        error.to_string().contains("su must be integer 0 or 1"),
        "{error}"
    );
    assert!(
        store
            .account_by_username(&operator_username())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .account_by_username(&"valid".parse().unwrap())
            .await
            .unwrap()
            .unwrap()
            .su
    );
    assert!(store.load().await.unwrap().entities.is_empty());
    std::fs::remove_file(path).unwrap();
}
