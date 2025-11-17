import type { AppConfig } from "ordinary-sdk";
export * from "ordinary-sdk";

export type LogFields = Record<string, string | number | boolean>;

export interface LogLine {
    timestamp: [string]; // ISO string
    level: ["TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR"];
    fields: [LogFields];
    spans: LogFields[];
}

export interface Project {
    path: string | null,
    config: AppConfig | null,
    port: number | null,
}

export type ParentView =
    | "content"
    | "dashboard"
    | "assets"
    | "presentation"
    | "models"
    | "integrations"
    | "actions"
    | "identity"
    | "settings"
    | "servers"
    | "projects"
    | "preferences";

export type PresentationChildren =
    | "templates"
    | "themes"
    | "components";

export type IdentityChildren =
    | "accounts"
    | "security"
    | "flags";

export type DashboardChildren =
    | "system"
    | "performance"
    | "logs";

type OptionalPre = '' | `-${string}`
type SemVer = `${number}.${number}.${number}${OptionalPre}`;
export type HostComponent = `ordinary-${SemVer}` | `ordinaryd-${SemVer}` | `cargo-${SemVer}` | `wasm-bindgen-${SemVer}` | `wasm-opt-${number}` | `pnpm-${SemVer}`;
