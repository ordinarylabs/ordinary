use notatype::{Field, Kind};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct RefreshToken {
    pub lifetime: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AccessToken {
    pub lifetime: u64,
    pub definition: Kind,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AuthConfig {
    pub refresh_token: RefreshToken,
    pub access_token: AccessToken,
}

#[derive(Deserialize, Serialize, Clone)]
pub enum TemplateCache {
    Never,
    Static,
    Computed,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateField {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub enum TemplateRefFieldBind {
    Token { field: String },
    Segment { name: String },
    Param { name: String },
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateRefField {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub bind: Option<TemplateRefFieldBind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub fields: Option<Vec<TemplateRefField>>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateRef {
    pub name: String,
    pub fields: Vec<TemplateRefField>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateConfig {
    pub name: String,
    pub path: String,
    pub mime: String,
    pub route: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub cache: Option<TemplateCache>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub fields: Option<Vec<TemplateField>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub globals: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub models: Option<Vec<TemplateRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub content: Option<Vec<TemplateRef>>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct AssetsConfig {
    pub dir_path: String,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct GlobalDeclaration {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Globals {
    pub declarations: Vec<GlobalDeclaration>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Flag {
    pub name: String,
    /// must be less than 100
    pub percentage: u8,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Flags {
    pub declarations: Vec<Flag>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ContentDefinition {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Content {
    pub file_path: String,
    pub definitions: Vec<ContentDefinition>,
}

#[derive(Deserialize, Serialize, Clone)]
pub enum ModelRelationship {
    Ref,
    Owns,
    OwnedBy,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelLink {
    pub name: String,
    pub model: String,
    pub rel: ModelRelationship,
    pub limit: usize,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelField {
    pub name: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub indexed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub unique: Option<bool>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelConfig {
    pub name: String,
    pub fields: Vec<ModelField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub links: Option<Vec<ModelLink>>,
}

#[derive(Deserialize, Serialize)]
pub struct StorageConfig {
    pub models: Vec<ModelConfig>,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum IntegrationKind {
    Rest {
        method: String,
        headers: Vec<(String, String)>,
    },
    Grpc {
        metadata: Vec<(String, String)>,
    },
    CapnProto,
    GraphQL,
    Postgres {
        statement: String,
    },
    OpenSearch,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct IntegrationConfig {
    pub name: String,
    pub kind: IntegrationKind,
    pub endpoint: String,
    pub send: Kind,
    pub recv: Kind,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ActionLang {
    Rust,
    JavaScript,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ActionAccessModelOps {
    Create,
    Read,
    Update,
    Delete,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ActionAccessAuthOps {
    SetTokenFields,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ActionAccess {
    Model {
        name: String,
        ops: Vec<ActionAccessModelOps>,
    },
    Integration {
        name: String,
    },
    Action {
        name: String,
    },
    Auth {
        ops: Vec<ActionAccessAuthOps>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ActionTrigger {
    Job,
    Form,
    // validate that the accepts type its compatible with the registration trigger
    Registration,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ActionConfig {
    pub name: String,
    pub lang: ActionLang,
    pub dir_path: String,
    pub access: Vec<ActionAccess>,
    pub accepts: Kind,
    pub returns: Kind,
    pub triggers: Vec<ActionTrigger>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct AppConfig {
    pub domain: String,
    pub auth: AuthConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub globals: Option<Globals>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub flags: Option<Flags>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub content: Option<Content>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub models: Option<Vec<ModelConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub integrations: Option<Vec<IntegrationConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub actions: Option<Vec<ActionConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub assets: Option<AssetsConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub templates: Option<Vec<TemplateConfig>>,
}
