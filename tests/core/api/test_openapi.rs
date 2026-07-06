use my_axum::core::api::openapi::ApiDoc;
use serde_json::Value;
use utoipa::OpenApi;
use utoipa::openapi::RefOr;
use utoipa::openapi::security::{HttpAuthScheme, SecurityScheme};

fn resolve_enum<'a>(doc: &'a Value, schema: &'a Value) -> Option<&'a Vec<Value>> {
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return Some(values);
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let name = reference.strip_prefix("#/components/schemas/")?;
        return doc["components"]["schemas"][name]
            .get("enum")
            .and_then(Value::as_array);
    }
    for key in ["allOf", "oneOf", "anyOf"] {
        if let Some(items) = schema.get(key).and_then(Value::as_array) {
            for item in items {
                if let Some(values) = resolve_enum(doc, item) {
                    return Some(values);
                }
            }
        }
    }
    None
}

fn param_schema<'a>(doc: &'a Value, path: &str, method: &str, name: &str) -> &'a Value {
    doc["paths"][path][method]["parameters"]
        .as_array()
        .unwrap_or_else(|| panic!("missing parameters for {method} {path}"))
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("missing param {name} on {method} {path}"))
        .get("schema")
        .unwrap_or_else(|| panic!("missing schema for param {name} on {method} {path}"))
}

fn assert_all_refs_resolve(doc: &Value, node: &Value) {
    match node {
        Value::Object(map) => {
            if let Some(reference) = map.get("$ref").and_then(Value::as_str)
                && let Some(name) = reference.strip_prefix("#/components/schemas/")
            {
                assert!(
                    doc["components"]["schemas"].get(name).is_some(),
                    "dangling OpenAPI $ref: {reference}"
                );
            }
            for value in map.values() {
                assert_all_refs_resolve(doc, value);
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_all_refs_resolve(doc, item);
            }
        }
        _ => {}
    }
}

#[test]
fn test_openapi_doc_security_and_serialization() {
    let api_doc = ApiDoc::openapi();
    assert!(!api_doc.info.title.is_empty() && !api_doc.info.version.is_empty());
    assert!(!api_doc.paths.paths.is_empty());

    let components = api_doc.components.as_ref().expect("components");
    assert_eq!(components.security_schemes.len(), 1);
    match components.security_schemes.get("bearer_auth").unwrap() {
        RefOr::T(SecurityScheme::Http(http)) => {
            assert!(matches!(http.scheme, HttpAuthScheme::Bearer));
            assert_eq!(http.bearer_format.as_deref(), Some("JWT"));
        }
        _ => panic!("expected bearer_auth to use HTTP bearer"),
    }

    let doc: Value = serde_json::to_value(&api_doc).unwrap();
    let json = serde_json::to_string(&doc).unwrap();
    assert!(json.contains("bearer_auth") && !json.contains("runbook_token"));
    let tags: Vec<&str> = doc["tags"]
        .as_array()
        .expect("top-level tags")
        .iter()
        .map(|tag| tag["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        tags,
        vec![
            "Admin", "Auth", "Drive", "Feedback", "File", "Folder", "Health", "Passkey", "Runbook",
            "Session", "Task", "Upload", "User"
        ]
    );

    // Query & path enum parameters must expose enum values (not plain strings).
    assert_eq!(
        resolve_enum(&doc, param_schema(&doc, "/api/v1/user/", "get", "role"))
            .expect("user search role enum"),
        &vec![Value::from("admin"), Value::from("user")]
    );
    assert_eq!(
        resolve_enum(&doc, param_schema(&doc, "/api/v1/feedback/", "get", "kind"))
            .expect("feedback kind enum"),
        &vec![
            Value::from("bug"),
            Value::from("suggestion"),
            Value::from("other")
        ]
    );
    assert_eq!(
        resolve_enum(
            &doc,
            param_schema(&doc, "/api/v1/feedback/", "get", "status")
        )
        .expect("feedback status enum"),
        &vec![
            Value::from("open"),
            Value::from("in_progress"),
            Value::from("resolved"),
            Value::from("closed")
        ]
    );
    assert_eq!(
        resolve_enum(&doc, param_schema(&doc, "/api/v1/file/", "get", "media"))
            .expect("file media enum"),
        &vec![
            Value::from("audio"),
            Value::from("video"),
            Value::from("image"),
            Value::from("document")
        ]
    );
    assert_eq!(
        resolve_enum(&doc, param_schema(&doc, "/api/v1/file/", "get", "group_by"))
            .expect("file group_by enum"),
        &vec![
            Value::from("folder"),
            Value::from("date"),
            Value::from("type"),
            Value::from("size")
        ]
    );
    assert!(
        resolve_enum(
            &doc,
            param_schema(&doc, "/api/v1/admin/config/{key}/", "get", "key")
        )
        .expect("system config key enum")
        .contains(&Value::from("export.concurrent_per_user"))
    );

    // Request/response DTO enum properties must also resolve to enums.
    let schemas = &doc["components"]["schemas"];
    for dto in ["UserCreateDTO", "UserRoleDTO", "UserDTO", "ProfileDTO"] {
        assert_eq!(
            resolve_enum(&doc, &schemas[dto]["properties"]["role"])
                .unwrap_or_else(|| panic!("{dto}.role should be an enum")),
            &vec![Value::from("admin"), Value::from("user")]
        );
    }
    for dto in ["SystemConfigCreateDTO", "SystemConfigDTO"] {
        assert!(
            resolve_enum(&doc, &schemas[dto]["properties"]["key"])
                .unwrap_or_else(|| panic!("{dto}.key should be an enum"))
                .contains(&Value::from("export.concurrent_per_user"))
        );
    }

    assert_all_refs_resolve(&doc, &doc);
}
