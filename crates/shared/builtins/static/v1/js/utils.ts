// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import __wbg_init from "../wasm/client";
import {getAccess} from "./auth";

type CacheSendHeaders = {
    ["If-None-Match"]?: string,
    ["If-Modified-Since"]?: string,
};

type CacheRecvHeaders = {
    ["Content-Type"]?: string,
    Expires?: string,
    ETag?: string,
    ["Last-Modified"]?: string,
    ["Content-Encoding"]?: string,
};

type CacheItem = {
    expires?: string,
    body: Uint8Array<ArrayBuffer>,
    send_headers: CacheSendHeaders,
    recv_headers: CacheRecvHeaders,
};

const CACHE = "cache";

async function getSetCache(url: string, item?: CacheItem) {
    if (item) {
        const mime = item.recv_headers['Content-Type'];

        if (mime) {
            let [encoding, compressed] = await compress(item.body, mime);

            item.recv_headers["Content-Encoding"] = encoding;
            item.body = compressed;
        }
    }

    return new Promise<CacheItem | undefined>((resolve, reject) => {
        const cacheDB = indexedDB.open("OrdinaryCache", 2);

        cacheDB.onerror = (evt) => {
            reject(evt);
        };

        cacheDB.onupgradeneeded = () => {
            const db = cacheDB.result;

            db?.createObjectStore(
                CACHE,
                {keyPath: 'url', autoIncrement: true}
            );
        };

        cacheDB.onsuccess = async () => {
            const db = cacheDB.result;

            const cacheStore = db
                .transaction(CACHE, "readwrite")
                .objectStore(CACHE)

            if (item) {
                let req = cacheStore.put({
                    url,
                    item,
                });

                req.onerror = (evt) => {
                    reject(evt);
                };
                req.onsuccess = () => {
                    resolve(undefined);
                }
            } else {
                const req = cacheStore.get(url);

                req.onerror = (evt) => {
                    reject(evt);
                };
                req.onsuccess = () => {
                    const res = req.result;
                    if (res?.item) {
                        resolve(res.item);
                    } else {
                        resolve(undefined);
                    }
                }
            }
        };
    });
}

export async function cachedFetch(moduleOrPath: string | Request | URL, force?: boolean) {
    let url = "";

    let send_headers: CacheSendHeaders = {};
    let recv_headers: CacheRecvHeaders = {};

    if (typeof moduleOrPath === 'string') {
        url = moduleOrPath;
    } else if (typeof Request === 'function' && moduleOrPath instanceof Request) {
        url = moduleOrPath.url;
    } else if (typeof URL === 'function' && moduleOrPath instanceof URL) {
        url = moduleOrPath.href;
    }

    try {
        const cacheResult = await getSetCache(url);

        if (cacheResult) {
            if (!force && cacheResult.expires && new Date(cacheResult.expires).valueOf() > new Date().valueOf()) {
                return new Response(cacheResult.body, {headers: cacheResult.recv_headers});
            } else {
                send_headers = cacheResult.send_headers;
            }

            recv_headers = cacheResult.recv_headers;
        }

        let res = await fetch(moduleOrPath, {
            headers: {
                ...send_headers,
                ...(await getHeaders("", false) ?? {}),
            },
        });

        const content_type = res.headers.get("Content-Type");
        if (content_type) recv_headers["Content-Type"] = content_type;

        const expires = res.headers.get("Expires");
        if (expires) recv_headers.Expires = expires;

        const etag = res.headers.get("ETag");
        if (etag) {
            send_headers["If-None-Match"] = etag;
            recv_headers.ETag = etag;
        }

        const last_modified = res.headers.get("Last-Modified");
        if (last_modified) {
            send_headers["If-Modified-Since"] = last_modified;
            recv_headers["Last-Modified"] = last_modified;
        }

        if (res.status === 304) {
            if (cacheResult) {
                return new Response(cacheResult.body, {headers: recv_headers});
            }
        }

        const bytes = await res.bytes();
        await getSetCache(url, {
            body: bytes,
            send_headers,
            recv_headers,
            expires: expires ?? undefined,
        })

        return new Response(bytes, {headers: recv_headers});
    } catch (err) {
        console.error(err);
        throw err;
    }
}

let wasmInitialized = false;

export async function wasmInit(path: string) {
    if (!wasmInitialized) {
        let cachedWasm = cachedFetch(path);
        await __wbg_init(cachedWasm);

        wasmInitialized = true;
    }
}

export function base64encode(value: Uint8Array<ArrayBuffer>) {
    return value.toBase64({
        omitPadding: true,
        alphabet: "base64url"
    });
}

export function base64decode(value: string) {
    return Uint8Array.fromBase64(value, {
        alphabet: "base64url",
    });
}

export async function compress(value: string | Uint8Array<ArrayBuffer>, mime: string) {
    const blob = new Blob([value], {type: mime});

    const deflate = await (new Response(blob.stream().pipeThrough(
        new CompressionStream('deflate'),
    ))).bytes();

    return ['deflate', deflate] as const;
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


const CORRELATION = 'ORDINARY_CORRELATION_ID';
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

export async function getHeaders(baseRoute: string, cookies_enabled: boolean, params?: {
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

    const token = authorization ? await getAccess(baseRoute, cookies, cookies_enabled) : new Uint8Array([]);

    return {
        ...(requestId ? {'x-request-id': crypto.randomUUID()} : {}),
        ...(correlationId ? {'x-correlation-id': getCorrelationId()} : {}),
        ...(authorization ? {'authorization': `Bearer ${base64encode(token)}`} : {}),
    }
}