// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

// noinspection ES6MissingAwait

import {build, deploy, getConfig, installAll, patch, update, uploadAll, writeAll,} from "../bridge";
import type {Project} from "../types";

export async function setNewProject(newProjPath: string, port: number): Promise<Project> {
    const newConfig = await getConfig(newProjPath);

    await build(newProjPath);

    update(newProjPath);
    writeAll(newProjPath);
    uploadAll(newProjPath);
    installAll(newProjPath);

    return {config: newConfig, port, path: newProjPath};
}