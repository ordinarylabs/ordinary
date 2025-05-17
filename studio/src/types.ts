export interface Field {
    idx: number,
    name: string,
    kind: Kind,
    indexed?: boolean,
    unique?: boolean,
}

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
    | 'Uuid'
    | 'Blob'
    | 'String'
    | { List: { kind: Kind }, Object: null }
    | { Object: { name: string, fields: Field[] }, List: null }

export interface AssetsConfig {
    dir_path: string,
}

export interface ModelConfig {
    name: string,
    fields: Field[],
}

export interface ActionConfig {
    name: string,
    dir_path: string,
}

export interface TemplateField {
    name: string,
    value: string,
}

export type TemplateRefFieldBind = {
    Token: {
        field: string,
    }
} | {
    Segment: {
        name: string,
    }
} | {
    Param: {
        name: string,
    }
}

export interface TemplateRefField {
    name: string,
    bind: TemplateRefFieldBind,
}[]

export interface TemplateRef {
    name: string,
    fields: TemplateRefField[],
}

export interface TemplateConfig {
    name: string,
    path: string,
    cache: string,
    mime: string,
    route: string,
    fields?: TemplateField[],
    globals?: string[],
    models?: TemplateRef[],
    content?: TemplateRef[],
}

export interface ContentDefinition {
    name: string,
    fields: Field[],
}

export interface ContentObject {
    name: string,
    fields: {
        name: string,
        value: any,
    }[],
}

interface Global {
    name: string,
    value: string,
}

interface Flag {
    name: string,
    percentage: number,
}

export interface AppConfig {
    domain: string,
    assets?: AssetsConfig,
    models?: ModelConfig[],
    actions?: ActionConfig[],
    templates?: TemplateConfig[],
    globals?: { declarations: Global[] },
    flags?: { declarations: Flag[] },
    content?: {
        definitions: ContentDefinition[],
        objects: ContentObject[],
    },
}