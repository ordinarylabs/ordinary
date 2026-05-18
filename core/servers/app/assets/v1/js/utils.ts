// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import __wbg_init from "../wasm/client";

type CacheSendHeaders = {
    ["If-None-Match"]?: string,
    ["If-Modified-Since"]?: string,
};

type CacheRecvHeaders = {
    ["Content-Type"]?: string,
    Expires?: string,
    ETag?: string,
    ["Last-Modified"]?: string
};

type CacheItem = {
    expires?: string,
    body: Uint8Array<ArrayBuffer>,
    send_headers: CacheSendHeaders,
    recv_headers: CacheRecvHeaders,
};

// todo: compress the body
async function getSetCache(url: string, item?: CacheItem) {
    return new Promise<CacheItem | undefined>((resolve, reject) => {
        const cacheDB = indexedDB.open("OrdinaryCache", 2);

        cacheDB.onerror = (evt) => {
            reject(evt);
        };

        cacheDB.onupgradeneeded = () => {
            const db = cacheDB.result;

            db?.createObjectStore(
                "cache",
                {keyPath: 'url', autoIncrement: true}
            );
        };

        cacheDB.onsuccess = () => {
            const db = cacheDB.result;

            const cacheStore = db
                .transaction("cache", "readwrite")
                .objectStore("cache")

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

// todo: look at the [Cache](https://developer.mozilla.org/en-US/docs/Web/API/Cache) API
export async function cachedFetch(moduleOrPath: string | Request | URL) {
    let url = "";

    if (typeof moduleOrPath === 'string') {
        url = moduleOrPath;
    } else if (typeof Request === 'function' && moduleOrPath instanceof Request) {
        url = moduleOrPath.url;
    } else if (typeof URL === 'function' && moduleOrPath instanceof URL) {
        url = moduleOrPath.href;
    }

    let send_headers: CacheSendHeaders = {};
    let recv_headers: CacheRecvHeaders = {};

    try {
        const cacheResult = await getSetCache(url);

        if (cacheResult) {
            if (cacheResult.expires && new Date(cacheResult.expires).valueOf() > new Date().valueOf()) {
                return new Response(cacheResult.body, {headers: cacheResult.recv_headers});
            } else {
                send_headers = cacheResult.send_headers;
            }

            recv_headers = cacheResult.recv_headers;
        }

        let res = await fetch(moduleOrPath, {
            headers: send_headers,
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

export async function wasmInit() {
    if (!wasmInitialized) {
        let cachedWasm = cachedFetch("/.ordinary/v1/wasm");
        await __wbg_init(cachedWasm);

        wasmInitialized = true;
    }
}

export function base64encode(value: Uint8Array<ArrayBuffer>) {
    // @ts-ignore
    return value.toBase64({
        omitPadding: true,
        alphabet: "base64url"
    });
}

export function base64decode(value: string) {
    // @ts-ignore
    return Uint8Array.fromBase64(value, {
        alphabet: "base64url",
    });
}

export async function compress(value: string, mime: string) {
    const blob = new Blob([value], {type: mime});

    const deflate = await (new Response(blob.stream().pipeThrough(
        new CompressionStream('deflate'),
    ))).bytes();

    return ['deflate', deflate];
}

export function decompress(value: Uint8Array<ArrayBuffer>, mime: string, compression: "deflate" | "deflate-raw" | "gzip") {
    const blob = new Blob([value], {type: mime});

    return (new Response(blob.stream().pipeThrough(
        new DecompressionStream(compression),
    )));
}