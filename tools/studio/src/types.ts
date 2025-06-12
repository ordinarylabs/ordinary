export interface Project {
    path: string | null,
    config: AppConfig | null,
    port: number | null,
}

export type ParentView =
    | "assets"
    | "templates"
    | "themes"
    | "content"
    | "models"
    | "actions"
    | "integrations"
    | "identity"
    | "explorer";

export interface Field {
    idx: number,
    name: string,
    kind: Kind,
    indexed?: boolean,
    tooltip?: string,
}

export interface EnumOpt {
    idx: 0,
    name: string,
}

export type TimeUnit = 'Seconds';

export type Kind =
    | 'Void'
    | 'Bool'
    | 'I8'
    | 'U8'
    | 'I16'
    | 'U16'
    | 'I32'
    | 'U32'
    | 'I64'
    | 'U64'
    | 'F32'
    | 'F64'
    | { Timestamp: { unit: TimeUnit }, Enum: null, List: null, Object: null }
    | 'Uuid'
    | 'Blob'
    | 'String'
    | { Enum: { name: string, opts: EnumOpt[] }, List: null, Object: null, Timestamp: null }
    | { List: { kind: Kind }, Enum: null, Object: null, Timestamp: null }
    | { Object: { name: string, fields: Field[] }, Enum: null, List: null, Timestamp: null }


type PasswordProtocol = 'Opaque';
type ClientPasswordHash = 'Sha256';

export interface PasswordConfig {
    protocol: PasswordProtocol,
    client_hash: ClientPasswordHash,
}

export type TotpAlgorithm = 'Sha1';

export interface TotpConfig {
    template?: string,
    algorithm: TotpAlgorithm,
}

export interface MfaConfig {
    totp: TotpConfig,
}

type TokenAlgorithm = 'DsaEd25519' | 'HmacBlake2b256';

export interface RefreshTokenConfig {
    algorithm: TokenAlgorithm,
    lifetime: number,
    rotation: number,
}

export interface AccessTokenConfig {
    algorithm: TokenAlgorithm,
    lifetime: number,
    rotation: number,
    claims: Field[],
}

export interface AuthConfig {
    password: PasswordConfig,
    mfa: MfaConfig,
    refresh_token: RefreshTokenConfig,
    access_token: AccessTokenConfig,
}

export interface Check {
    // todo
}

export interface AssetsConfig {
    dir_path: string,
}

export type UuidVersion = 'V4' | 'V7';

export interface ModelConfig {
    idx: number,
    name: string,
    uuid?: UuidVersion,
    fields: Field[],
}

export interface LinkVal {
    model: string,
    name: string,
}

export type LinkConfig =
    | { OneHasOne: { source: LinkVal, target: LinkVal, cascade?: boolean }, OneHasMany: null, ManyHasOne: null, ManyToMany: null }
    | { OneHasMany: { one: LinkVal, many: LinkVal, cascade?: boolean }, OneHasOne: null, ManyHasOne: null, ManyToMany: null }
    | { ManyHasOne: { many: LinkVal, one: LinkVal }, OneHasMany: null, OneHasOne: null, ManyToMany: null }
    | { ManyToMany: { first: LinkVal, second: LinkVal }, OneHasMany: null, ManyHasOne: null, OneHasOne: null }

export type ActionLang = 'Rust';

type AuthOp = 'SetTokenFields';

type ModelOp =
    | 'Insert'
    | 'Get'
    | 'Query'
    | 'Search'
    | 'Update'
    | 'Delete';

type ActionPermission =
    | { Auth: { ops: AuthOp[] }, Model: null, Content: null, Integration: null, Action: null }
    | { Model: { name: string, ops: ModelOp[] }, Auth: null, Content: null, Integration: null, Action: null }
    | { Content: { name: string }, Auth: null, Model: null, Integration: null, Action: null }
    | { Integration: { name: string }, Auth: null, Model: null, Content: null, Action: null }
    | { Action: { name: string }, Auth: null, Model: null, Content: null, Integration: null }

type HttpMethod = 'PUT' | 'POST' | 'GET' | 'DELETE';

type ActionTrigger =
    | 'Ordinary'
    | 'Registration'
    | { Rest: { route: string, method: HttpMethod }, Form: null, Content: null }
    | { Form: { route: string, method: HttpMethod, redirect?: string }, Rest: null, Content: null }
    | { Content: { name: string }, Rest: null, Form: null };

export interface ActionConfig {
    idx: number,
    name: string,
    lang: ActionLang,
    dir_path: string,

    access: ActionPermission[]

    protected?: Check,

    accepts: Kind,
    returns: Kind,

    triggered_by: ActionTrigger[]
}

export interface TemplateField {
    idx: number,
    name: string,
    value: string,
}

export type TemplateRefFieldBind = {
    Token: {
        field: string,
    },
    Segment: null,
    Content: null,
} | {
    Segment: {
        name: string,
    },
    Token: null,
    Content: null,
} | {
    Content: {
        name: string,
        field: string,
    }
    Token: null,
    Segment: null,
}

export interface TemplateRefField {
    name: string,
    bind?: TemplateRefFieldBind,
}[]

export interface TemplateRef {
    name: string,
    fields: TemplateRefField[],
}

export interface TemplateConfig {
    idx: number,
    name: string,
    path: string,
    cache: string,
    mime: string,
    route: string,
    fields?: TemplateField[],
    globals?: string[],
    models?: TemplateRef[],
    content?: TemplateRef[],
    actions?: string[],
}

export interface ContentDefinition {
    idx: number,
    name: string,
    fields: Field[],
}

export interface ContentObject {
    instance_of: string,
    fields: {
        name: string,
        value: any,
    }[],
}

interface Global {
    name: string,
    value: string,
}

interface FlagOption {
    idx: number,
    name: string,
    percentage: number,
}

interface Flag {
    idx: number,
    name: string,
    options: FlagOption[],
}

interface ErrorConfig {
    template: string,
}

export interface AppConfig {
    domain: string,
    version: string,
    port: number,

    error?: ErrorConfig,

    auth?: AuthConfig,

    assets?: AssetsConfig,
    models?: ModelConfig[],
    links?: LinkConfig[],
    actions?: ActionConfig[],
    templates?: TemplateConfig[],
    globals?: Global[],
    flags?: Flag[],
    content?: {
        file_path: string,
        definitions: ContentDefinition[],
    },
}