use musce::action::{
    Actors, Delivery, Event, Preference, SCREENREADER, SettingRegistry, Settings, StagedEvent,
    resolve,
};
use musce::auth::{AccountStatus, AccountView, LoginVeto};
use musce::wire::{ConnectionId, EventKind};
use musce::world::{Change, Controls, EntityBuilder, Json, Mark, Relation, RelationKind, World};

#[test]
fn relation_changes_report_the_prior_target() {
    let mut world = World::new();
    let kinds: &[RelationKind] = world.relation_kinds();
    assert!(kinds.iter().any(|kind| kind.tag == Controls::TARGET_TAG));
    let source = world.spawn(EntityBuilder::new()).unwrap();
    let first = world.spawn(EntityBuilder::new()).unwrap();
    let second = world.spawn(EntityBuilder::new()).unwrap();
    world.relate::<Controls>(source, first).unwrap();
    let mark: Mark = world.journal_mark();
    world.relate::<Controls>(source, second).unwrap();
    assert_eq!(
        world.changes_since(mark),
        &[Change::Relation {
            source,
            tag: Controls::TARGET_TAG,
            was: Some(first),
        }]
    );
}

#[test]
fn resolve_accepts_a_typed_delivery_callback() {
    let conn = ConnectionId(3);
    let event = StagedEvent::new(Event::to_connection(conn, EventKind::Feedback, "hello"));
    let mut recipients = Vec::new();
    resolve(
        &World::new(),
        &Actors::default(),
        event,
        &mut |delivery: Delivery| {
            recipients.push(delivery.to);
        },
    );
    assert_eq!(recipients, [conn]);
}

#[test]
fn parsed_preferences_apply_to_settings() {
    let registry = SettingRegistry::default();
    let preference: Preference = registry.get("screenreader").unwrap().parse("on").unwrap();
    let mut settings = Settings::default();
    settings.apply_temporary(&preference);
    assert!(settings.get(&SCREENREADER));
}

#[test]
fn login_veto_can_match_account_status() {
    let veto: LoginVeto = |account| {
        assert_eq!(account.status, AccountStatus::Active);
        Ok(())
    };
    veto(&AccountView {
        username: "reader",
        status: AccountStatus::Active,
        app_data: &Json::Null,
    })
    .unwrap();
}
