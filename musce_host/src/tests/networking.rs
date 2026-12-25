use super::*;
use tokio::net::TcpListener;

#[tokio::test]
async fn bind_failure_prevents_game_seed() {
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let store = store_with_operator().await;
    let mut app = test_app();
    app.seed = |_, _| panic!("game must not seed after a bind failure");
    let mut config = Config::headless();
    config.network.tcp = Some(TcpListenerConfig::new(occupied.local_addr().unwrap()));
    let error = run(store, config, Arc::new(AtomicBool::new(true)), app)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::AddrInUse
    );
}

#[tokio::test]
async fn host_return_releases_network_listeners() {
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = reservation.local_addr().unwrap();
    drop(reservation);
    let store = store_with_operator().await;
    let mut config = Config::headless();
    config.network.tcp = Some(TcpListenerConfig::new(addr));
    run(store, config, Arc::new(AtomicBool::new(true)), test_app())
        .await
        .unwrap();
    assert!(TcpListener::bind(addr).await.is_ok());
}

#[tokio::test]
async fn system_panic_reports_the_cause_and_releases_the_listener() {
    let mut app = test_app();
    app.systems.push(|_| panic!("system fault"));
    let (addr, shutdown, running) = start_host(store_with_operator().await, app).await;
    let error = stops_with_error(shutdown, running).await;
    assert!(error.contains("sim thread panicked"), "{error}");
    assert!(error.contains("system fault"), "{error}");
    TcpListener::bind(addr).await.unwrap();
}

#[tokio::test]
async fn resource_panic_after_the_final_save_fails_the_run_and_releases_the_listener() {
    struct Fault;
    impl Drop for Fault {
        fn drop(&mut self) {
            panic!("resource drop fault");
        }
    }
    let store = store_with_operator().await;
    let mut app = test_app();
    app.seed = |world, _| {
        world.spawn(EntityBuilder::new()).unwrap();
        world.insert_resource(Fault);
        Ok(())
    };
    let (addr, shutdown, running) = start_host(store.clone(), app).await;
    shutdown.store(true, Ordering::Relaxed);
    let error = running.await.unwrap().unwrap_err().to_string();
    assert!(error.contains("sim thread panicked"), "{error}");
    assert!(error.contains("resource drop fault"), "{error}");
    assert_eq!(store.load().await.unwrap().entities.len(), 1);
    TcpListener::bind(addr).await.unwrap();
}

/// Boot the host on a free loopback raw TCP port against `store`.
async fn start_host(
    store: WorldStore,
    app: App,
) -> (
    std::net::SocketAddr,
    Arc<AtomicBool>,
    tokio::task::JoinHandle<Result<RunReport, Box<dyn std::error::Error + Send + Sync>>>,
) {
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = reservation.local_addr().unwrap();
    drop(reservation);
    let mut config = Config::headless();
    config.tick_interval = Duration::from_millis(10);
    config.save_every = 10_000;
    config.network.tcp = Some(TcpListenerConfig::new(addr));
    let shutdown = Arc::new(AtomicBool::new(false));
    let running = tokio::spawn(run(store, config, shutdown.clone(), app));
    (addr, shutdown, running)
}

/// The account `builder` has password `secret`.
async fn store_with_builder() -> WorldStore {
    let store = store_with_operator().await;
    let mut builder = musce_auth::Account::new("builder".parse().unwrap());
    builder.credential = Some(musce_auth::Credential::hash("secret").unwrap());
    store.account_upsert(&builder).await.unwrap();
    store
}

async fn connect_raw_tcp(addr: std::net::SocketAddr) -> tokio::net::TcpStream {
    for _ in 0..200 {
        if let Ok(stream) = tokio::net::TcpStream::connect(addr).await {
            return stream;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the host never accepted a raw TCP connection");
}

/// A web page in a local browser can POST a text body to the raw TCP port. The
/// request line closes the connection, so no body line runs as a command.
#[tokio::test]
async fn http_post_to_raw_tcp_runs_no_command() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let store = store_with_operator().await;
    let (addr, shutdown, running) = start_host(store.clone(), test_app()).await;
    let mut stream = connect_raw_tcp(addr).await;
    let body = "@account new intruder takeover\n";
    let request = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut output = String::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_string(&mut output))
        .await
        .expect("the server kept an HTTP connection open")
        .unwrap();
    assert!(
        !output.contains("administer accounts"),
        "a body line ran as a command: {output:?}"
    );
    let operator = store
        .account_by_username(&operator_username())
        .await
        .unwrap()
        .unwrap();
    let intruder = store
        .account_by_username(&"intruder".parse().unwrap())
        .await
        .unwrap();
    shutdown.store(true, Ordering::Relaxed);
    running.await.unwrap().unwrap();
    assert!(intruder.is_none(), "a body line created an account");
    assert!(
        !operator.credential.unwrap().verify("takeover").unwrap(),
        "a body line set the operator password"
    );
}

/// `run` must return an error on its own, without a shutdown request.
async fn stops_with_error(
    shutdown: Arc<AtomicBool>,
    mut running: tokio::task::JoinHandle<
        Result<RunReport, Box<dyn std::error::Error + Send + Sync>>,
    >,
) -> String {
    let result = tokio::time::timeout(Duration::from_secs(10), &mut running).await;
    if result.is_err() {
        shutdown.store(true, Ordering::Relaxed);
        let late = running.await.unwrap();
        panic!("the run kept going after a task died; at shutdown it returned {late:?}");
    }
    result.unwrap().unwrap().unwrap_err().to_string()
}

/// The app's login veto runs inside the account task, so a veto that panics ends
/// that task while the sim is running.
#[tokio::test]
async fn a_dead_account_task_stops_the_run_with_an_error() {
    use tokio::io::AsyncWriteExt;
    let mut app = test_app();
    app.login_veto = |_| panic!("veto fault");
    let (addr, shutdown, running) = start_host(store_with_builder().await, app).await;
    let mut stream = connect_raw_tcp(addr).await;
    stream.write_all(b"@login builder secret\n").await.unwrap();
    let error = stops_with_error(shutdown, running).await;
    assert!(error.contains("account task stopped"), "{error}");
    assert!(error.contains("veto fault"), "{error}");
}

/// The app's cold decoder runs inside the cold task, so a decoder that panics ends
/// that task while the sim is running.
#[tokio::test]
async fn a_dead_cold_task_stops_the_run_with_an_error() {
    use tokio::io::AsyncWriteExt;
    let mut app = test_app();
    app.seed = |world, _| {
        world.spawn(EntityBuilder::new()).unwrap();
        Ok(())
    };
    app.choose_actor = |world, _| {
        world
            .query::<&musce_core::Id>()
            .iter()
            .next()
            .map(|id| id.0)
    };
    app.commands
        .register("scribble", musce_action::Gate::Open, |ctx, _| {
            ctx.cold_write("page", b"words".to_vec());
            ctx.cold_read("page", EventKind::Narration);
        });
    app.decode_cold = |_| panic!("decoder fault");
    let store = store_with_operator().await;
    let (addr, shutdown, running) = start_host(store, app).await;
    let mut stream = connect_raw_tcp(addr).await;
    stream.write_all(b"@play\nscribble\n").await.unwrap();
    let error = stops_with_error(shutdown, running).await;
    assert!(error.contains("cold task stopped"), "{error}");
    assert!(error.contains("decoder fault"), "{error}");
}

#[tokio::test]
async fn boot_refuses_a_superuser_with_no_password() {
    static SEEDED: AtomicBool = AtomicBool::new(false);
    let store = test_store().await;
    store.accounts_init().await.unwrap();
    let mut stranded = musce_auth::Account::new(operator_username());
    stranded.su = true;
    store.account_upsert(&stranded).await.unwrap();
    let mut app = test_app();
    app.seed = |_, _| {
        SEEDED.store(true, Ordering::Relaxed);
        Ok(())
    };
    let error = run(
        store,
        Config::headless(),
        Arc::new(AtomicBool::new(true)),
        app,
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(error.contains("\"operator\" has no password"), "{error}");
    assert!(!SEEDED.load(Ordering::Relaxed));
}
