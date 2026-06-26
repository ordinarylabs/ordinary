// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {cachedFetch, getHeaders} from "../../../v1/js/utils";

export const BASE_ACCOUNTS_ROUTE = "/.ordinary/v1/accounts";

let version: string;

export async function getVersion() {
    if (version) return version;

    try {
        const res = await fetch('/.ordinary/version', {
            headers: await getHeaders(BASE_ACCOUNTS_ROUTE, false),
        });

        version = await res.text();
        return version;
    } catch (err) {
        console.error(err);
        return '0.0.0';
    }
}

interface Flag {
    name: string,
    options: { name: string, percentage: number }[]
}

interface OrdinaryConfig {
    version: string,
    logging?: {
        client?: {
            max_delay?: number,
            min_delay?: number,
            max_buffer?: number,
            min_buffer?: number,
        }
    },
    flags?: Flag[],
    auth?: {
        cookies_enabled?: boolean,
    }
}

const SCHEMA_PATH = '/.ordinary/schema';
let config: OrdinaryConfig;

export async function getSchema() {
    if (config) return config;

    const DEFAULT_CONFIG = {
        version: await getVersion(),
        flags: [],
        auth: {
            cookies_enabled: false,
        }
    };
    
    try {
        const res = await cachedFetch(SCHEMA_PATH);
        const json = await res.json();
        
        config = {...DEFAULT_CONFIG, ...json};

        if (config.version !== DEFAULT_CONFIG.version) {
            const res = await cachedFetch(SCHEMA_PATH, true);
            const json = await res.json();

            config = {...DEFAULT_CONFIG, ...json};
        }
    } catch (e) {
        config = DEFAULT_CONFIG;
    }

    return config;
}
