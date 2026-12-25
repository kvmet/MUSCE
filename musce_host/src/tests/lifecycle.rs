use super::*;
use std::io::{Error, ErrorKind};
use tokio::sync::Semaphore;

#[tokio::test]
async fn late_login_replies_leave_the_outbox_free_for_a_live_connection() {
    use crate::accounts::{AccountEffect, AccountResponse};
    use musce_proto::{ConnectionId, ConnectionSecurity, Input, TransportKind};

    let mut config = headless_config(Duration::from_millis(1), 10_000);
    config.limits.event_capacity = 1;
    let mut host = start_sim(config, test_app());
    for conn in [ConnectionId(1), ConnectionId(2)] {
        host.result_tx
            .send(AccountOutcome {
                conn,
                line: "Login failed.".into(),
                effect: AccountEffect::Authentication(None),
                response: AccountResponse::Event,
                accepted: false,
            })
            .unwrap();
    }
    let connection = ConnectionId(3);
    host.inbox_tx
        .try_send(Incoming {
            connection,
            input: Input::Connected {
                security: ConnectionSecurity::plaintext(None, TransportKind::RawTcp),
                caps: Default::default(),
            },
        })
        .unwrap();
    let greeting = tokio::time::timeout(Duration::from_secs(2), host.event_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(greeting.to, connection);
    host.shutdown.store(true, Ordering::Relaxed);
    let snapshot = host.snap_rx.recv().await.unwrap();
    host.ack_tx.send(Ack::Saved(snapshot.deletes)).unwrap();
    host.done_rx.await.unwrap().unwrap();
    host.sim.await.unwrap();
    assert!(host.event_rx.is_empty());
}

#[test]
fn host_channel_limits_match_tokio() {
    let set_limits: [fn(&mut RuntimeLimits, usize); 4] = [
        |limits, n| limits.inbox_capacity = n,
        |limits, n| limits.event_capacity = n,
        |limits, n| limits.cold_capacity = n,
        |limits, n| limits.account_capacity = n,
    ];
    for set_limit in set_limits {
        let mut config = Config::headless();
        for capacity in [0, Semaphore::MAX_PERMITS + 1, Semaphore::MAX_PERMITS] {
            set_limit(&mut config.limits, capacity);
            let result = validate_config(&config);
            if capacity == Semaphore::MAX_PERMITS {
                result.unwrap();
            } else {
                assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidInput);
            }
        }
    }
}

#[test]
fn shutdown_timeout_preserves_the_triggering_failure() {
    for failure in [
        "cannot encode price on EntityId(1)",
        "cold task stopped: decoder fault",
    ] {
        let error = finish_run(
            Err(failure.into()),
            Err(Error::new(ErrorKind::TimedOut, "peer stalled")),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(failure), "{error}");
        assert!(error.contains("peer stalled"), "{error}");
    }
}

#[test]
fn network_failure_keeps_its_type_even_when_the_sim_detects_a_closed_outbox() {
    for outcome in [
        Ok(RunReport { ticks: 1, saves: 1 }),
        Err(OUTBOX_CLOSED.into()),
    ] {
        let error = finish_run(outcome, Err(ErrorKind::BrokenPipe.into())).unwrap_err();
        assert_eq!(
            error.downcast_ref::<Error>().unwrap().kind(),
            ErrorKind::BrokenPipe
        );
    }
}
