use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::constant::SystemConfigKey;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SystemConfigDTO {
    #[schema(value_type = SystemConfigKey)]
    pub key: String,
    /// The value in effect: the admin override, or the default.
    pub value: i64,
    pub default_value: i64,
    pub min: i64,
    pub max: i64,
    pub description: String,
    /// Set when an admin changed the value; `None` means the default is used.
    pub updated_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SystemConfigListDTO {
    pub items: Vec<SystemConfigDTO>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SystemConfigCreateDTO {
    #[schema(value_type = SystemConfigKey)]
    pub key: String,
    pub value: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SystemConfigUpdateDTO {
    pub value: i64,
}
