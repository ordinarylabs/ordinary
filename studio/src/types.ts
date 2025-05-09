interface AssetsConfig {
    dir_path: string,
}

interface ModelConfig {
    name: string,
    fields: {
        idx: number,
        name: string,
        kind: string,
        indexed?: boolean,
        unique?: boolean,
    }[]
}

interface ActionConfig {
    name: string,
    dir_path: string,
}

interface TemplateField {
    name: string,
    value: string,
}

type TemplateModelFieldBinding = {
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

interface TemplateModelField {
    name: string,
    bind: TemplateModelFieldBinding,
}[]

interface TemplateModel {
    name: string,
    fields: TemplateModelField[],
}

interface TemplateConfig {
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