use super::*;
use tokio::net::TcpListener;

#[tokio::test]
async fn bind_failure_returns_before_sim_starts() {
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let mut app = test_app();
    app.seed = |_| panic!("sim must not start after a bind failure");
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
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let mut config = Config::headless();
    config.network.tcp = Some(TcpListenerConfig::new(addr));
    run(store, config, Arc::new(AtomicBool::new(true)), test_app())
        .await
        .unwrap();
    assert!(TcpListener::bind(addr).await.is_ok());
}
