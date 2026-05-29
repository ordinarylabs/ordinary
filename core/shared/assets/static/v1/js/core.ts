// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {getAccess} from "./auth"
import {base64encode, cachedFetch, compress} from "./utils";

const CORRELATION = 'ORDINARY_CORRELATION_ID';

export const ALG = {
    // 'Sha512': 'SHA-512',
    // 'Sha384': 'SHA-384',
    'Sha256': 'SHA-256',
};

let correlationId: string;

export function getCorrelationId() {
    if (correlationId) return correlationId;

    correlationId = sessionStorage.getItem(CORRELATION) ?? '';

    if (correlationId) {
        return correlationId;
    }

    correlationId = crypto.randomUUID();
    sessionStorage.setItem(CORRELATION, correlationId);

    return correlationId;
}

let version: string;

export async function getVersion() {
    if (version) return version;

    try {
        const res = await fetch('/.ordinary/version', {
            headers: await getHeaders(),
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

    try {
        const res = await cachedFetch(SCHEMA_PATH);
        config = await res.json();

        if (config.version !== await getVersion()) {
            const res = await cachedFetch(SCHEMA_PATH, true);
            config = await res.json();
        }
    } catch (e) {
        config = {
            version: await getVersion(),
            flags: [],
            auth: {
                cookies_enabled: false,
            }
        };
    }

    return config;
}

export async function tryCompress(value: string, mime: string, force: boolean) {
    const [compression, compressed] = await compress(value, mime)
    const useCompressed = compressed.length < value.length || force;

    return {
        body: useCompressed ? compressed : value,
        headers: {
            'content-type': mime,
            ...(useCompressed ? {'content-encoding': compression} : {}),
        },
    };
}

export async function getHeaders(params?: {
    cookies?: boolean,
    requestId?: boolean,
    correlationId?: boolean,
    authorization?: boolean,
}) {
    const {
        cookies = true,
        requestId = true,
        correlationId = true,
        authorization = false,
    } = params ?? {};

    const token = authorization ? await getAccess(cookies) : new Uint8Array([]);

    return {
        ...(requestId ? {'x-request-id': crypto.randomUUID()} : {}),
        ...(correlationId ? {'x-correlation-id': getCorrelationId()} : {}),
        ...(authorization ? {'authorization': `Bearer ${base64encode(token)}`} : {}),
    }
}