// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

export interface Field {
    idx: number,
    name: string,
    kind: Kind,
    indexed?: boolean,
    queryable?: boolean,
    searchable?: boolean,
    mapping?: string,
    doc?: string,
    compressed?: boolean,
    encrypted?: boolean,
}

export interface EnumOpt {
    idx: number,
    name: string,
}

export type TimeUnit = 'Seconds';

export type Kind =
    | { Ref: { model: string, field: string, many?: boolean }, Enum: null, List: null, Timestamp: null, Object: null }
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
    | { Timestamp: { unit: TimeUnit }, Enum: null, List: null, Object: null, Ref: null }
    | 'Uuid'
    | 'Blob'
    | 'String'
    | 'Url'
    | 'Json'
    | 'Markdown'
    | { Enum: { name: string, opts: EnumOpt[] }, List: null, Object: null, Timestamp: null, Ref: null }
    | { List: { kind: Kind }, Enum: null, Object: null, Timestamp: null, Ref: null }
    | { Object: { name: string, fields: Field[] }, Enum: null, List: null, Timestamp: null, Ref: null };


type PasswordProtocol = 'Opaque';
type ClientPasswordHash = 'Sha256';

export interface PasswordConfig {
    protocol: PasswordProtocol,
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

export type InviteMode =
    | 'Viral';
// | 'Selective'
// | { Limited: { count: number, interval_s?: number } };

export interface InviteConfig {
    lifetime: number,
    mode: InviteMode,
}

export interface AuthConfig {
    password: PasswordConfig,
    mfa: MfaConfig,
    refresh_token: RefreshTokenConfig,
    access_token: AccessTokenConfig,
    client_hash: ClientPasswordHash,
    cookies_enabled: boolean,
    invite?: InviteConfig,
}

export interface Check {
    // todo
}

export interface AssetsConfig {
    dir_path: string,
    minify_css?: boolean,
    minify_js?: boolean,
}

export type UuidVersion = 'V4' | 'V7';

export interface ModelConfig {
    idx: number,
    name: string,
    uuid?: UuidVersion,
    fields: Field[],
}

type IntegrationProtocol =
    | {
    Json: {
        method: string,
        headers: [string, string][],
    }, Grpc: null
}
    | { Grpc: {}, Json: null }

export interface IntegrationConfig {
    idx: number,
    name: string,
    protocol: IntegrationProtocol,
    endpoint: string,
    send: Kind,
    recv: Kind,
}

export type ActionLang = `Rust` | `JavaScript`;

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
    | { Json: { route: string, method: HttpMethod }, Form: null, Content: null }
    | { Form: { route: string, method: HttpMethod, redirect?: string }, Json: null, Content: null }
    | { Content: { name: string }, Json: null, Form: null };

export interface ActionConfig {
    ffi: {
        version: 'V1',
        serialization: 'FlexBufferVector' | 'Json',
    },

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
} | {
    Segment: {
        name: string,
    },
    Token: null,
} | {
    Token: null,
    Segment: null,
}

export interface TemplateRefField {
    name: string,
    bind?: TemplateRefFieldBind,
}

export interface TemplateRef {
    idx: number,
    name: string,
    fields: TemplateRefField[],
    all?: string,
}

export interface TemplateConfig {
    ffi: {
        version: 'V1',
        serialization: 'FlexBufferVector' | 'Json',
    },
    idx: number,
    name: string,
    path: string,
    cache?: {
        call?: 'Never' | 'Static' | 'Derived',
        http?: string,
    },
    mime: string,
    route: string,
    minify?: boolean,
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
    uuid: string,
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

export interface OrdinaryConfig {
    domain: string,
    version: string,
    port: number,

    error?: ErrorConfig,

    auth?: AuthConfig,

    assets?: AssetsConfig,
    models?: ModelConfig[],
    actions?: ActionConfig[],
    integrations?: IntegrationConfig[],
    templates?: TemplateConfig[],
    globals?: Global[],
    flags?: Flag[],
    content?: {
        file_path: string,
        definitions: ContentDefinition[],
    },
}