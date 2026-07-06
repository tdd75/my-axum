use axum::http::StatusCode;
use my_axum::core::dto::error_dto::ErrorDTO;
use my_axum::core::dto::util::{ToJson, deserialize_with_fields, serialize_status_code};
use serde::{Deserialize, Serialize, Serializer, ser::Error as _};
use serde_json::json;

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct TestDto {
    name: String,
    age: i32,
    email: Option<String>,
}

#[derive(Serialize)]
struct StatusHolder {
    #[serde(serialize_with = "serialize_status_code")]
    status: StatusCode,
}

#[derive(Serialize)]
struct JsonHolder {
    value: &'static str,
}
impl ToJson for JsonHolder {}

struct FailingJson;
impl Serialize for FailingJson {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Err(S::Error::custom("intentional serialization failure"))
    }
}
impl ToJson for FailingJson {}

#[test]
fn test_dto_util_serialization_and_deserialization() {
    let serialized = serde_json::to_string(&StatusHolder {
        status: StatusCode::NOT_FOUND,
    })
    .unwrap();
    assert!(serialized.contains("\"status\":404"));

    let (dto, fields): (TestDto, Vec<String>) = deserialize_with_fields(
        json!({ "name": "John", "age": 30, "email": "john@example.com" }),
        "en",
    )
    .unwrap();
    assert_eq!(
        (dto.name.as_str(), dto.age, dto.email.as_deref()),
        ("John", 30, Some("john@example.com"))
    );
    assert!(fields.contains(&"name".to_string()) && fields.contains(&"email".to_string()));

    let non_obj: ErrorDTO =
        deserialize_with_fields::<TestDto>(json!("not-an-object"), "en").unwrap_err();
    assert_eq!(non_obj.status, StatusCode::BAD_REQUEST);
    assert_eq!(non_obj.message, "Request body must be a JSON object");

    let bad_schema: ErrorDTO =
        deserialize_with_fields::<TestDto>(json!({"name": "John"}), "en").unwrap_err();
    assert_eq!(bad_schema.status, StatusCode::BAD_REQUEST);
    assert!(bad_schema.message.starts_with("Invalid request body:"));

    assert_eq!(JsonHolder { value: "ok" }.to_json()["value"], "ok");
    assert!(
        JsonHolder { value: "ok" }
            .to_json_string()
            .contains("\"ok\"")
    );
    assert_eq!(
        FailingJson.to_json(),
        json!({"error": "Failed to serialize error"})
    );
    assert_eq!(
        FailingJson.to_json_string(),
        r#"{"error":"Failed to serialize error"}"#
    );
}
