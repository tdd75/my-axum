use my_axum::core::{context::Context, db::filter::FieldFilter, db::ordering::SortOrder};
use my_axum::repository::user_repository::{
    self, NewUser, UserChangeset, UserOrderByField, UserSearchParams,
};
use uuid::Uuid;

use crate::setup::app::TestApp;

fn new_user(
    email: impl Into<String>,
    first_name: Option<&str>,
    last_name: Option<&str>,
    phone: Option<&str>,
) -> NewUser {
    NewUser {
        email: email.into(),
        password: "password123@".to_string(),
        first_name: first_name.map(str::to_string),
        last_name: last_name.map(str::to_string),
        phone: phone.map(str::to_string),
        role: "user".to_string(),
        ..Default::default()
    }
}

#[tokio::test]
async fn test_find_by_id_success() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let created_user = user_repository::create(
        &context,
        new_user(
            "find_by_id@example.com",
            Some("Find"),
            Some("ById"),
            Some("+11234567890"),
        ),
    )
    .await?;

    // Test find_by_id
    let result = user_repository::find_by_id(&context, created_user.id).await?;

    assert!(result.is_some());
    let user = result.unwrap();
    assert_eq!(user.email, "find_by_id@example.com");

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_find_by_id_not_found() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    // Test with non-existent ID
    let result = user_repository::find_by_id(&context, Uuid::from_u128(999999)).await?;

    assert!(result.is_none());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_find_by_email_success() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    user_repository::create(
        &context,
        new_user(
            "find_by_email@example.com",
            Some("Find"),
            Some("ByEmail"),
            Some("+11234567890"),
        ),
    )
    .await?;

    // Test find_by_email
    let result = user_repository::find_by_email(&context, "find_by_email@example.com").await?;

    assert!(result.is_some());
    let user = result.unwrap();
    assert_eq!(user.email, "find_by_email@example.com");

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_find_by_email_not_found() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    // Test with non-existent email
    let result = user_repository::find_by_email(&context, "nonexistent@example.com").await?;

    assert!(result.is_none());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_create_user() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let created_user = user_repository::create(
        &context,
        new_user(
            "create_user@example.com",
            Some("Create"),
            Some("User"),
            Some("+11234567890"),
        ),
    )
    .await?;

    assert!(!created_user.id.is_nil());
    assert_eq!(created_user.email, "create_user@example.com");
    assert!(created_user.created_at.is_some());
    assert!(created_user.updated_at.is_some());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_delete_user() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let created_user = user_repository::create(
        &context,
        new_user(
            "delete_user@example.com",
            Some("Delete"),
            Some("User"),
            Some("+11234567890"),
        ),
    )
    .await?;

    // Delete the user
    let active_model: my_axum::model::user::User = created_user.clone();
    user_repository::delete(&context, active_model).await?;

    // Verify deletion
    let result = user_repository::find_by_id(&context, created_user.id).await?;
    assert!(result.is_none());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_no_filters() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let users = vec![
        new_user(
            "search1@example.com",
            Some("Alice"),
            Some("Johnson"),
            Some("+11234567890"),
        ),
        new_user(
            "search2@example.com",
            Some("Bob"),
            Some("Smith"),
            Some("+11234567891"),
        ),
        new_user(
            "search3@example.com",
            Some("Charlie"),
            Some("Brown"),
            Some("+11234567892"),
        ),
    ];

    for user in users {
        user_repository::create(&context, user).await?;
    }

    // Search without filters (should return all users with default pagination)
    let (result, _total_count) =
        user_repository::search(&context, &UserSearchParams::default()).await?;

    assert!(result.len() >= 3); // Should contain at least the 3 users we created

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_by_email() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let users = vec![
        new_user(
            "email_filter_test1@example.com",
            Some("Alice"),
            Some("Johnson"),
            None,
        ),
        new_user(
            "email_filter_test2@example.com",
            Some("Bob"),
            Some("Smith"),
            None,
        ),
        new_user("other@example.com", Some("Charlie"), Some("Brown"), None),
    ];

    for user in users {
        user_repository::create(&context, user).await?;
    }

    // Search by email containing "email_filter_test"
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("email_filter_test"),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|u| u.email.contains("email_filter_test")));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_by_first_name() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let users = vec![
        new_user(
            "first_name_test1@example.com",
            Some("Alexander"),
            Some("Johnson"),
            None,
        ),
        new_user(
            "first_name_test2@example.com",
            Some("Alexandra"),
            Some("Smith"),
            None,
        ),
        new_user(
            "first_name_test3@example.com",
            Some("Bob"),
            Some("Brown"),
            None,
        ),
    ];

    for user in users {
        user_repository::create(&context, user).await?;
    }

    // Search by first name containing "Alex"
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            first_name_contains: Some("Alex"),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 2);
    assert!(
        result
            .iter()
            .all(|u| u.first_name.as_ref().unwrap().contains("Alex"))
    );

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_by_last_name() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let users = vec![
        new_user(
            "last_name_test1@example.com",
            Some("Alice"),
            Some("Johnson"),
            None,
        ),
        new_user(
            "last_name_test2@example.com",
            Some("Bob"),
            Some("Johnson"),
            None,
        ),
        new_user(
            "last_name_test3@example.com",
            Some("Charlie"),
            Some("Smith"),
            None,
        ),
    ];

    for user in users {
        user_repository::create(&context, user).await?;
    }

    // Search by last name "Johnson"
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            last_name_contains: Some("Johnson"),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 2);
    assert!(
        result
            .iter()
            .all(|u| u.last_name.as_ref().unwrap().contains("Johnson"))
    );

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_multiple_filters() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let users = vec![
        new_user(
            "multi_filter_alice@test.com",
            Some("Alice"),
            Some("Johnson"),
            None,
        ),
        new_user(
            "multi_filter_bob@test.com",
            Some("Alice"),
            Some("Smith"),
            None,
        ),
        new_user(
            "other_domain@example.com",
            Some("Alice"),
            Some("Johnson"),
            None,
        ),
    ];

    for user in users {
        user_repository::create(&context, user).await?;
    }

    // Search with multiple filters: email contains "test" AND first_name contains "Alice" AND last_name contains "Johnson"
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            first_name_contains: Some("Alice"),
            last_name_contains: Some("Johnson"),
            email_contains: Some("test"),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 1);
    let user = &result[0];
    assert!(user.email.contains("test"));
    assert_eq!(user.first_name.as_ref().unwrap(), "Alice");
    assert_eq!(user.last_name.as_ref().unwrap(), "Johnson");

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_pagination() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for i in 1..=15 {
        user_repository::create(
            &context,
            new_user(
                format!("pagination_test_{i}@example.com"),
                Some(&format!("User{i}")),
                Some("Test"),
                None,
            ),
        )
        .await?;
    }

    // Create ordering for consistent pagination

    // Test first page (page 1) with page size 5
    let (page1_result, page1_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("pagination_test"),
            page: Some(1),
            page_size: Some(5),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(page1_result.len(), 5);
    assert_eq!(page1_count, 15);

    // Test second page (page 2) with page size 5
    let (page2_result, page2_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("pagination_test"),
            page: Some(2),
            page_size: Some(5),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(page2_result.len(), 5);
    assert_eq!(page2_count, 15);

    // Test third page (page 3) with page size 5
    let (page3_result, page3_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("pagination_test"),
            page: Some(3),
            page_size: Some(5),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(page3_result.len(), 5);
    assert_eq!(page3_count, 15);

    // Test fourth page (page 4) with page size 5 - should have no results or fewer
    let (page4_result, page4_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("pagination_test"),
            page: Some(4),
            page_size: Some(5),
            ..Default::default()
        },
    )
    .await?;

    assert!(page4_result.len() <= 5);
    assert_eq!(page4_count, 15);

    // Ensure pages contain different users
    let page1_emails: std::collections::HashSet<_> =
        page1_result.iter().map(|u| &u.email).collect();
    let page2_emails: std::collections::HashSet<_> =
        page2_result.iter().map(|u| &u.email).collect();

    assert!(page1_emails.is_disjoint(&page2_emails));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_order_by_before_pagination() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for email_suffix in ["delta", "bravo", "charlie", "alpha"] {
        user_repository::create(
            &context,
            new_user(
                format!("repo_order_page_{email_suffix}@example.com"),
                Some(email_suffix),
                Some("OrderPage"),
                None,
            ),
        )
        .await?;
    }

    let (result, total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("repo_order_page_"),
            order_by: vec![(UserOrderByField::Email, SortOrder::Asc)],
            page: Some(1),
            page_size: Some(2),
            ..Default::default()
        },
    )
    .await?;

    let emails: Vec<&str> = result.iter().map(|user| user.email.as_str()).collect();

    assert_eq!(total_count, 4);
    assert_eq!(
        emails,
        vec![
            "repo_order_page_alpha@example.com",
            "repo_order_page_bravo@example.com",
        ]
    );

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_empty_result() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    // Search for non-existent data
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            email_contains: Some("nonexistent"),
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 0);

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_update_user_all_fields() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let initial_user = NewUser {
        email: "update_test@example.com".to_string(),
        password: "old_password".to_string(),
        first_name: Some("Old".to_string()),
        last_name: Some("Name".to_string()),
        phone: Some("+11234567890".to_string()),
        role: "user".to_string(),
        ..Default::default()
    };

    let created_user = user_repository::create(&context, initial_user).await?;
    let initial_updated_at = created_user.updated_at.clone();

    // Update all fields
    let changes = UserChangeset::default()
        .email("new_email@example.com".to_string())
        .password("new_password".to_string())
        .first_name(Some("New".to_string()))
        .last_name(Some("Updated".to_string()))
        .phone(Some("+1987654321".to_string()));
    let updated_user = user_repository::update(&context, created_user.id, changes).await?;

    // Verify all fields were updated
    assert_eq!(updated_user.email, "new_email@example.com");
    assert_eq!(updated_user.password, "new_password");
    assert_eq!(updated_user.first_name.unwrap(), "New");
    assert_eq!(updated_user.last_name.unwrap(), "Updated");
    assert_eq!(updated_user.phone.unwrap(), "+1987654321");

    // Verify updated_at was changed
    assert_ne!(updated_user.updated_at, initial_updated_at);
    assert!(updated_user.updated_at > initial_updated_at);

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_update_user_partial_fields() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let initial_user = NewUser {
        email: "partial_update@example.com".to_string(),
        password: "original_password".to_string(),
        first_name: Some("Original".to_string()),
        last_name: Some("LastName".to_string()),
        phone: Some("+11112223333".to_string()),
        role: "user".to_string(),
        ..Default::default()
    };

    let created_user = user_repository::create(&context, initial_user).await?;

    // Update only email and first_name
    let changes = UserChangeset::default()
        .email("updated_email@example.com".to_string())
        .first_name(Some("Updated".to_string()));
    let updated_user = user_repository::update(&context, created_user.id, changes).await?;

    // Verify only specified fields were updated
    assert_eq!(updated_user.email, "updated_email@example.com");
    assert_eq!(updated_user.password, "original_password"); // unchanged
    assert_eq!(updated_user.first_name.unwrap(), "Updated");
    assert_eq!(updated_user.last_name.unwrap(), "LastName"); // unchanged
    assert_eq!(updated_user.phone.unwrap(), "+11112223333"); // unchanged
    assert_eq!(updated_user.updated_user_id, created_user.updated_user_id); // unchanged

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_independent_changesets_preserve_other_writes_and_clear_nullable_fields()
-> color_eyre::Result<()> {
    let app = TestApp::spawn_app().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user = user_repository::create(
        &context,
        NewUser {
            email: "changes@example.com".into(),
            password: "original".into(),
            phone: Some("123".into()),
            ..Default::default()
        },
    )
    .await?;

    let profile = UserChangeset::default().phone(None);
    let credentials = UserChangeset::default().password("changed".into());
    let updated = user_repository::update(&context, user.id, credentials).await?;
    assert_eq!(updated.phone, user.phone);
    let updated = user_repository::update(&context, user.id, profile).await?;
    assert_eq!(updated.password, "changed");
    assert_eq!(updated.phone, None);
    assert_eq!(updated.created_at, user.created_at);
    Ok(())
}

#[tokio::test]
async fn test_update_user_not_found() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    // Try to update non-existent user
    let result = user_repository::update(
        &context,
        Uuid::from_u128(999999),
        UserChangeset::default().phone(None),
    )
    .await;

    // Should return an error when trying to update non-existent user
    assert!(result.is_err());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_update_user_no_changes() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let initial_user = new_user(
        "no_changes@example.com",
        Some("NoChange"),
        Some("User"),
        Some("+15551234567"),
    );

    let created_user = user_repository::create(&context, initial_user).await?;
    let initial_updated_at = created_user.updated_at.clone();

    let updated_user =
        user_repository::update(&context, created_user.id, UserChangeset::default()).await?;

    // Verify all original fields remain the same except updated_at
    assert_eq!(updated_user.email, created_user.email);
    assert_eq!(updated_user.password, created_user.password);
    assert_eq!(updated_user.first_name, created_user.first_name);
    assert_eq!(updated_user.last_name, created_user.last_name);
    assert_eq!(updated_user.phone, created_user.phone);
    assert_eq!(updated_user.updated_user_id, created_user.updated_user_id);

    // updated_at should still be updated even with no field changes
    assert!(updated_user.updated_at > initial_updated_at);

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_update_user_clear_optional_fields() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let initial_user = new_user(
        "clear_fields@example.com",
        Some("Clear"),
        Some("Fields"),
        Some("+19998887777"),
    );

    let created_user = user_repository::create(&context, initial_user).await?;

    // Update with empty strings to simulate clearing fields
    let changes = UserChangeset::default()
        .first_name(Some("".to_string()))
        .last_name(Some("".to_string()))
        .phone(Some("".to_string()));
    let updated_user = user_repository::update(&context, created_user.id, changes).await?;

    // Verify optional fields were updated to empty strings
    assert_eq!(updated_user.first_name.unwrap(), "");
    assert_eq!(updated_user.last_name.unwrap(), "");
    assert_eq!(updated_user.phone.unwrap(), "");

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_by_ids() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let mut created_ids = Vec::new();
    for i in 1..=3 {
        let created = user_repository::create(
            &context,
            new_user(
                format!("ids_test_{i}@example.com"),
                Some(&format!("User{i}")),
                Some("IdsTest"),
                None,
            ),
        )
        .await?;
        created_ids.push(created.id);
    }

    // Search by specific ids
    let search_ids = vec![created_ids[0], created_ids[2]];
    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                ids: Some(&search_ids),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 2);
    let result_ids: Vec<Uuid> = result.iter().map(|u| u.id).collect();
    assert_eq!(result_ids, vec![created_ids[2], created_ids[0]]);

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_ordering_by_email() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for name in ["charlie", "alice", "bob"] {
        user_repository::create(
            &context,
            new_user(
                format!("{name}_order_test@example.com"),
                Some(name),
                Some("OrderTest"),
                None,
            ),
        )
        .await?;
    }

    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                last_name: FieldFilter::Value("OrderTest"),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::Email, SortOrder::Asc)],
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 3);
    assert!(result[0].email.contains("alice"));
    assert!(result[1].email.contains("bob"));
    assert!(result[2].email.contains("charlie"));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_ordering_by_first_name_desc() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for (i, name) in ["Alpha", "Gamma", "Beta"].iter().enumerate() {
        user_repository::create(
            &context,
            new_user(
                format!("fname_order_{i}@example.com"),
                Some(name),
                Some("FnameOrder"),
                None,
            ),
        )
        .await?;
    }

    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                last_name: FieldFilter::Value("FnameOrder"),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::FirstName, SortOrder::Desc)],
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 3);
    assert_eq!(result[0].first_name.as_deref(), Some("Gamma"));
    assert_eq!(result[1].first_name.as_deref(), Some("Beta"));
    assert_eq!(result[2].first_name.as_deref(), Some("Alpha"));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_ordering_by_last_name() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for (i, lname) in ["Zulu", "Alpha", "Mike"].iter().enumerate() {
        user_repository::create(
            &context,
            new_user(
                format!("lname_order_{i}@example.com"),
                Some("Same"),
                Some(lname),
                None,
            ),
        )
        .await?;
    }

    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                first_name: FieldFilter::Value("Same"),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::LastName, SortOrder::Asc)],
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 3);
    assert_eq!(result[0].last_name.as_deref(), Some("Alpha"));
    assert_eq!(result[1].last_name.as_deref(), Some("Mike"));
    assert_eq!(result[2].last_name.as_deref(), Some("Zulu"));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_ordering_by_created_at() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for i in 1..=3 {
        user_repository::create(
            &context,
            new_user(
                format!("created_order_{i}@example.com"),
                Some(&format!("User{i}")),
                Some("CreatedOrder"),
                None,
            ),
        )
        .await?;
    }

    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                last_name: FieldFilter::Value("CreatedOrder"),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::CreatedAt, SortOrder::Asc)],
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 3);

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_with_ordering_by_updated_at() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    for i in 1..=2 {
        user_repository::create(
            &context,
            new_user(
                format!("updated_order_{i}@example.com"),
                Some(&format!("User{i}")),
                Some("UpdatedOrder"),
                None,
            ),
        )
        .await?;
    }

    let (result, _total_count) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                last_name: FieldFilter::Value("UpdatedOrder"),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::UpdatedAt, SortOrder::Asc)],
            ..Default::default()
        },
    )
    .await?;

    assert_eq!(result.len(), 2);

    Ok::<_, color_eyre::Report>(())
}

#[test]
fn test_user_order_by_field_to_string() {
    assert_eq!(UserOrderByField::Id.to_string(), "id");
    assert_eq!(UserOrderByField::Email.to_string(), "email");
    assert_eq!(UserOrderByField::FirstName.to_string(), "first_name");
    assert_eq!(UserOrderByField::LastName.to_string(), "last_name");
    assert_eq!(UserOrderByField::CreatedAt.to_string(), "created_at");
    assert_eq!(UserOrderByField::UpdatedAt.to_string(), "updated_at");
}

#[tokio::test]
async fn test_delete_by_id() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let created = user_repository::create(
        &context,
        new_user(
            "delete_by_id@example.com",
            Some("Delete"),
            Some("ById"),
            None,
        ),
    )
    .await?;
    let id = created.id;

    user_repository::delete_by_id(&context, id).await?;

    let result = user_repository::find_by_id(&context, id).await?;
    assert!(result.is_none());

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_create_and_update_with_user_context() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_app().await;

    // First create a user without context user
    let context = Context::builder(test_app.begin_transaction().await).build();
    let created = user_repository::create(
        &context,
        new_user(
            "context_user_test@example.com",
            Some("Context"),
            Some("Test"),
            None,
        ),
    )
    .await?;
    assert!(created.created_user_id.is_none());

    // Now create a context with a user set, and update
    let mut context = context;
    context.user = Some(created.clone());

    let changes = UserChangeset::default().first_name(Some("Updated".to_string()));
    let updated = user_repository::update(&context, created.id, changes).await?;

    assert_eq!(updated.first_name, Some("Updated".to_string()));
    assert_eq!(updated.updated_user_id, Some(created.id));

    Ok::<_, color_eyre::Report>(())
}

#[tokio::test]
async fn test_search_nullable_field_filters() -> Result<(), color_eyre::Report> {
    let test_app = TestApp::spawn_db_only().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let verified = user_repository::create(
        &context,
        NewUser {
            email: "filter_verified@example.com".to_string(),
            first_name: Some("Named".to_string()),
            email_verified_at: Some("2026-01-01T00:00:00Z".to_string()),
            storage_quota_bytes: Some(4096),
            role: "user".to_string(),
            ..Default::default()
        },
    )
    .await?;
    let unverified = user_repository::create(
        &context,
        NewUser {
            email: "filter_unverified@example.com".to_string(),
            disabled_at: Some("2026-02-01T00:00:00Z".to_string()),
            role: "user".to_string(),
            ..Default::default()
        },
    )
    .await?;

    let (items, _) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                first_name: FieldFilter::IsNull,
                disabled_at: FieldFilter::IsNotNull,
                email_verified_at: FieldFilter::IsNull,
                storage_quota_bytes: FieldFilter::IsNull,
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![unverified.id]
    );

    let (items, _) = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                first_name: FieldFilter::IsNotNull,
                email_verified_at: FieldFilter::IsNotNull,
                disabled_at: FieldFilter::IsNull,
                storage_quota_bytes: FieldFilter::Value(4096),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![verified.id]
    );

    Ok(())
}

#[tokio::test]
async fn regression_stale_email_cannot_confirm_new_address() -> color_eyre::Result<()> {
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user =
        user_repository::create(&context, new_user("old@example.com", None, None, None)).await?;
    let id = user.id;
    user_repository::update(
        &context,
        id,
        UserChangeset::default().email("new@example.com".into()),
    )
    .await?;
    let err = my_axum::service::user_service::confirm_email(&context, user)
        .await
        .unwrap_err();
    assert_eq!(err.status, axum::http::StatusCode::CONFLICT);
    let current = user_repository::find_by_id(&context, id).await?.unwrap();
    assert_eq!(current.email, "new@example.com");
    assert!(current.email_verified_at.is_none());
    Ok(())
}
