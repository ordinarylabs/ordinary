export interface AssetsConfig {
    dir_path: string,
}

export interface ModelConfig {
    name: string,
    fields: {
        idx: number,
        name: string,
        kind: string,
        indexed?: boolean,
        unique?: boolean,
    }[]
}

export interface ActionConfig {
    name: string,
    dir_path: string,
}

export interface TemplateField {
    name: string,
    value: string,
}

export type TemplateModelFieldBinding = {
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

export interface TemplateModelField {
    name: string,
    bind: TemplateModelFieldBinding,
}[]

export interface TemplateModel {
    name: string,
    fields: TemplateModelField[],
}

export interface TemplateConfig {
    name: string,
    path: string,
    cache: string,
    mime: string,
    route: string,
    fields?: TemplateField[],
    models?: TemplateModel[],
}

export interface AppConfig {
    domain: string,
    assets?: AssetsConfig,
    models?: ModelConfig[],
    actions?: ActionConfig[],
    templates?: TemplateConfig[],
}