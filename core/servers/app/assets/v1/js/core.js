// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {getAccess} from "./auth"
import {base64decode, base64encode, compress, decompress} from "./utils";

const CORRELATION = 'ORDINARY_CORRELATION_ID';
const SCHEMA = 'ORDINARY_SCHEMA';

export const ALG = {
    // 'Sha512': 'SHA-512',
    // 'Sha384': 'SHA-384',
    'Sha256': 'SHA-256',
};

let correlationId;

export function getCorrelationId() {
    if (correlationId) return correlationId;

    correlationId = sessionStorage.getItem(CORRELATION);

    if (correlationId) {
        return correlationId;
    }

    correlationId = crypto.randomUUID();
    sessionStorage.setItem(CORRELATION, correlationId);

    return correlationId;
}

let version;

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

let config;

// todo: switch this to use `cachedFetch()`
export async function getSchema() {
    if (config) return config;

    const schema = localStorage.getItem(SCHEMA);

    if (schema) {
        const [compression, encoded] = schema.split(',');

        const decoded = base64decode(encoded);
        const decompressed = decompress(decoded, 'application/json', compression);

        config = await decompressed.json();

        if (config.version === await getVersion()) {
            return config;
        }
    }

    try {
        const res = await fetch('/.ordinary/schema', {
            headers: await getHeaders(),
        });
        config = await res.json();
    } catch (e) {
        config = {
            version: await getVersion(),
            flags: [],
            auth: {
                cookies_enabled: false,
            }
        };
    }

    const [compression, compressed] = await compress(JSON.stringify(config), 'application/json');
    const encoded = base64encode(compressed);

    localStorage.setItem(SCHEMA, `${compression},${encoded}`);

    return config;
}

export async function tryCompress(value, mime, force) {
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

export async function getHeaders(params) {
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