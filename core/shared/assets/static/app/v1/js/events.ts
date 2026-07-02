// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {getSchema, getVersion} from "./core";
import {getFlags} from "./flags";
import {getCorrelationId, tryCompress} from "../../../v1/js/utils";

const MIN_EVENT_DELAY_S = 5;
const MAX_EVENT_DELAY_S = 10;
const MAX_EVENT_BUFFER = 20;
const MAX_EVENT_BATCH = 15;

const MEMORY_ID = crypto.randomUUID();

function getTimezone() {
    if (Intl?.DateTimeFormat) {
        const timezone = new Intl.DateTimeFormat().resolvedOptions().timeZone;

        if (timezone) {
            return timezone;
        }
    }

    const currentYear = new Date().getFullYear();

    const offset = -Math.max(
        new Date(currentYear, 0, 1).getTimezoneOffset(),
        new Date(currentYear, 6, 1).getTimezoneOffset(),
    );

    return `UTC${offset >= 0 ? '+' : ''}${offset}`
}

type Level = 'TRACE' | 'DEBUG' | 'INFO' | 'WARN' | 'ERROR';

export const events: {
    [key: string]: (msg: string, fields?: any) => Promise<void>
} = {
    trace: (msg, fields) => recordEvent('TRACE', msg, fields),
    debug: (msg, fields) => recordEvent('DEBUG', msg, fields),
    info: (msg, fields) => recordEvent('INFO', msg, fields),
    warn: (msg, fields) => recordEvent('WARN', msg, fields),
    error: (msg, fields) => recordEvent('ERROR', msg, fields),
};

// allows app owner to check if requests are being loaded by a browser
export async function px() {
    await events.info("px", {
        ua: navigator.userAgent,
        ref: document.referrer,
    });
}

interface ClientEvent {
    ts: string,
    tz: string,
    lvl: Level,
    v: string,
    cid: string,
    mid: string,
    p: string,
    q: Record<string, string> | null,
    f: string | null,
    fld: string | null,
    flg: Record<string, string> | null,
    msg: string,
}

const EVENTS = "events";
const LEVEL = "lvl";

async function recordEvent(level: Level, message: string, fields: any) {
    let config = (await getSchema());
    const version = config?.version ?? await getVersion();

    const now = new Date();
    const flags = await getFlags() ?? {};

    // converts to microseconds
    let timestamp = now.toISOString().slice(0, -1) + "000Z";

    const event: ClientEvent = {
        ts: timestamp,
        tz: getTimezone(),
        lvl: level,
        v: version,
        cid: getCorrelationId(),
        mid: MEMORY_ID,
        p: location.pathname,
        q: location.search ? (new URLSearchParams(location.search)).entries().reduce<Record<string, string>>((acc, [key, value]) => {
            return {...acc, [key]: value};
        }, {}) : null,
        f: location.hash ? location.hash : null,
        fld: fields ?? null,
        flg: Object.getOwnPropertyNames(flags).length ? flags : null,
        msg: message,
    };

    const eventsDB = indexedDB.open("OrdinaryEvents", 1);

    eventsDB.onerror = (evt) => {
        console.error(evt);
    };

    eventsDB.onupgradeneeded = () => {
        const db = eventsDB.result;

        const eventsStore = db.createObjectStore(
            EVENTS,
            {keyPath: "ts", autoIncrement: true}
        );

        eventsStore.createIndex(LEVEL, LEVEL, {unique: false});
    };

    eventsDB.onsuccess = () => {
        const db = eventsDB.result;

        if (level === 'ERROR') {
            flushEvents(db, event);
        } else {
            const eventsStore = db
                .transaction(EVENTS, "readwrite")
                .objectStore(EVENTS)

            eventsStore.add(event);
            flushEventsDelayed(db);
        }
    };
}

let eventFlushTimeout: null | number = null;

async function flushEventsDelayed(db: IDBDatabase) {
    if (eventFlushTimeout) clearTimeout(eventFlushTimeout);

    eventFlushTimeout = setTimeout(() => {
        flushEvents(db);
    }, (await getActualDelayS()) * 1000);
}

async function getActualDelayS() {
    const clientConfig = (await getSchema())?.logging?.client;

    const maxDelayS = clientConfig?.max_delay ?? MAX_EVENT_DELAY_S;
    const minDelayS = clientConfig?.min_delay ?? MIN_EVENT_DELAY_S;

    return Math.floor(Math.random() * (maxDelayS - minDelayS + 1) + minDelayS);
}

async function flushEvents(db: IDBDatabase, immediate?: ClientEvent) {
    const clientConfig = (await getSchema())?.logging?.client;

    const maxBuffer = clientConfig?.max_buffer ?? MAX_EVENT_BUFFER;
    const maxBatch = clientConfig?.max_buffer ?? MAX_EVENT_BATCH;

    const actualDelayS = await getActualDelayS();

    const now = new Date();
    now.setHours(now.getSeconds() - actualDelayS);
    const tsThreshold = now.toISOString();

    const eventsStore = db
        .transaction(EVENTS, "readwrite")
        .objectStore(EVENTS);

    const levelIndex = eventsStore.index(LEVEL);

    const outEvents = immediate ? [immediate] : [];
    let lastCount = 0;

    const levelCursor = levelIndex.openCursor();

    levelCursor.onsuccess = async () => {
        const cursor = levelCursor.result;

        if (cursor) {
            const levelCount = levelIndex.count();

            levelCount.onsuccess = () => {
                lastCount = levelCount.result;
            };

            levelCount.onerror = (evt) => {
                console.error(evt);
            };

            if (cursor.value.ts < tsThreshold || lastCount > maxBuffer || outEvents.length < maxBatch) {
                outEvents.push(cursor.value);
                eventsStore.delete(cursor.primaryKey);

                cursor.continue();
                return;
            }
        }

        if (outEvents.length) {
            const req = await tryCompress(
                JSON.stringify(outEvents),
                'application/json',
                true
            );

            if (navigator.sendBeacon) {
                navigator.sendBeacon("/.ordinary/v1/events", req.body);
            }

            if (lastCount) await flushEventsDelayed(db);
        }
    };
}