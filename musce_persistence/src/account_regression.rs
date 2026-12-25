use super::*;

#[tokio::test]
async fn alternate_uuid_spelling_cannot_share_an_identity_or_count_as_superuser() {
    tests::with_store(async |store| {
        store.accounts_init().await.unwrap();
        let account = Account::new("plain".parse().unwrap());
        store.account_upsert(&account).await.unwrap();
        const ALIAS: &str = "INSERT INTO accounts (id, username, caps, su, status, app_data)
            SELECT replace(id, '-', ''), 'other', caps, TRUE, status, app_data
            FROM accounts WHERE username = 'plain'";
        store.execute(ALIAS).await.unwrap();
        let other = "other".parse().unwrap();
        for result in [
            store.account_by_username(&other).await.map(|_| ()),
            store.any_superuser().await.map(|_| ()),
        ] {
            assert!(matches!(result, Err(Error::MalformedAccount(reason))
                if reason.contains(&account.id.to_string())));
        }
        assert_eq!(
            store.account_by_id(&account.id).await.unwrap(),
            Some(account)
        );
    })
    .await;
}

#[tokio::test]
async fn account_id_cannot_be_null() {
    tests::with_store(async |store| {
        store.accounts_init().await.unwrap();
        let account = Account::new("plain".parse().unwrap());
        store.account_upsert(&account).await.unwrap();
        const CLEAR_ID: &str = "UPDATE accounts SET id = NULL";
        let error = store.execute(CLEAR_ID).await.unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().kind(),
            sqlx::error::ErrorKind::NotNullViolation
        );
    })
    .await;
}

#[tokio::test]
async fn sqlite_bootstrap_rejects_null_ids_in_existing_tables() {
    let store = SqliteStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    let ddl =
        accounts_table_ddl("INTEGER").replace("TEXT NOT NULL PRIMARY KEY", "TEXT PRIMARY KEY");
    sqlx::query(sqlx::AssertSqlSafe(ddl))
        .execute(&store.pool)
        .await
        .unwrap();
    store.accounts_init().await.unwrap();
    sqlx::query(
        "INSERT INTO accounts (id, username, caps, su, status, app_data)
         VALUES (NULL, 'other', '[]', 1, 'active', '{}')",
    )
    .execute(&store.pool)
    .await
    .unwrap();

    assert!(
        matches!(store.any_superuser().await, Err(Error::MalformedAccount(reason))
        if reason.contains("other") && reason.contains("NULL"))
    );
    let mut operator = Account::new("operator".parse().unwrap());
    operator.su = true;
    store.account_upsert(&operator).await.unwrap();
    assert!(matches!(
        store.any_superuser().await,
        Err(Error::MalformedAccount(_))
    ));
}

#[tokio::test]
async fn unreadable_app_data_preserves_the_previous_account() {
    tests::with_store(async |store| {
        store.accounts_init().await.unwrap();
        let original = Account::new("plain".parse().unwrap());
        store.account_upsert(&original).await.unwrap();
        let mut update = original.clone();
        update.app_data = (0..128).fold(Json::Null, |value, _| Json::Array(vec![value]));
        assert!(
            matches!(store.account_upsert(&update).await, Err(Error::MalformedAccount(reason))
            if reason.contains("app_data"))
        );
        assert_eq!(
            store.account_by_id(&original.id).await.unwrap().as_ref(),
            Some(&original)
        );
        assert_eq!(
            store.account_by_username(&original.username).await.unwrap(),
            Some(original)
        );
    })
    .await;
}
