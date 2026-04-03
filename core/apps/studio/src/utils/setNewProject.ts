// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

// noinspection ES6MissingAwait

import {build, getConfig, installAll, update, uploadAll, writeAll,} from "../bridge";
import {Project} from "../project";

export async function setNewProject(newProjPath: string, port: number): Promise<Project> {
    const newConfig = await getConfig(newProjPath);

    await build(newProjPath);

    await Promise.all([
        update(newProjPath),
        writeAll(newProjPath),
        uploadAll(newProjPath),
        installAll(newProjPath),
    ]);

    return new Project(newProjPath, newConfig, port);
}