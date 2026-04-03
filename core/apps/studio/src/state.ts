// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {getConfig} from "./bridge";

export function getSetProjPath(projPath?: string) {
    const projPaths = new Set<string>(JSON.parse(localStorage.getItem('PROJ_PATHS') ?? '[]'));

    if (typeof projPath === 'string') {
        projPaths.add(projPath);
        localStorage.setItem('PROJ_PATHS', JSON.stringify([...projPaths]));
        localStorage.setItem('PROJ_PATH', projPath);

        return [projPath, [...projPaths]] as const;
    } else {
        return [localStorage.getItem('PROJ_PATH') ?? null, [...projPaths]] as const;
    }
}

export async function getProjNames(): Promise<[string, string][]> {
    const projPaths = [...new Set<string>(JSON.parse(localStorage.getItem('PROJ_PATHS') ?? '[]'))];

    const projNames: [string, string][] = [];

    for (let i = 0; i < projPaths.length; i += 1) {
        const projPath = projPaths[i];
        const config = await getConfig(projPath);

        projNames.push([config.domain, projPath] as const);
    }

    return projNames;
}
