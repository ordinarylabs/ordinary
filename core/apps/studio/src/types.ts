// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import type {AppConfig as OrdinaryConfig} from "ordinary-sdk";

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
    config: OrdinaryConfig | null,
    port: number | null,
}

export type ParentView =
    | "content"
    | "insights"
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

export type InsightsChildren =
    | "metrics"
    | "logs"
    | "traces";

type OptionalPre = '' | `-${string}`
type SemVer = `${number}.${number}.${number}${OptionalPre}`;
export type HostComponent =
    | `cargo-${SemVer}`
    | `wasm-opt-${number}`
    | `pnpm-${SemVer}`;
