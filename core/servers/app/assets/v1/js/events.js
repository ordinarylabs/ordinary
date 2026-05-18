// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {getCorrelationId, getSchema, getVersion, tryCompress} from "./core";
import {getFlags} from "./flags";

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

export const events = {
    trace: (msg, fields) => recordEvent('trace', msg, fields),
    debug: (msg, fields) => recordEvent('debug', msg, fields),
    info: (msg, fields) => recordEvent('info', msg, fields),
    warn: (msg, fields) => recordEvent('warn', msg, fields),
    error: (msg, fields) => recordEvent('error', msg, fields),
};

async function recordEvent(level, message, fields) {
    let config = (await getSchema());
    const version = config?.version ?? await getVersion();

    const now = new Date();
    const flags = await getFlags();

    // convert to microseconds
    let timestamp = now.toISOString().slice(0, -1) + "000Z";

    const event = {
        ts: timestamp,
        tz: getTimezone(),
        lvl: level,
        v: version,
        cid: getCorrelationId(),
        mid: MEMORY_ID,
        p: location.pathname,
        q: location.search ? location.search : null,
        f: location.hash ? location.hash : null,
        fld: fields ?? null,
        flg: Object.getOwnPropertyNames(flags).length ? flags : null,
        msg: message,
    };

    const eventsDB = indexedDB.open("OrdinaryEvents", 1);

    eventsDB.onerror = (evt) => {
        console.error(evt);
    };

    eventsDB.onupgradeneeded = (evt) => {
        const db = evt.target.result;

        const eventsStore = db.createObjectStore(
            "events",
            {keyPath: "ts", autoIncrement: true}
        );

        eventsStore.createIndex("lvl", "lvl", {unique: false});
    };

    eventsDB.onsuccess = (evt) => {
        const db = evt.target.result;

        if (level === 'error') {
            flushEvents(db, event);
        } else {
            const eventsStore = db
                .transaction("events", "readwrite")
                .objectStore("events")

            eventsStore.add(event);
            flushEventsDelayed(db);
        }
    };
}

let eventFlushTimeout = null;

async function flushEventsDelayed(db) {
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

async function flushEvents(db, immediate) {
    const clientConfig = (await getSchema())?.logging?.client;

    const maxBuffer = clientConfig?.max_buffer ?? MAX_EVENT_BUFFER;
    const maxBatch = clientConfig?.max_buffer ?? MAX_EVENT_BATCH;

    const actualDelayS = await getActualDelayS();

    const now = new Date();
    now.setHours(now.getSeconds() - actualDelayS);
    const tsThreshold = now.toISOString();

    const eventsStore = db
        .transaction("events", "readwrite")
        .objectStore("events");

    const levelIndex = eventsStore.index("lvl");

    const outEvents = immediate ? [immediate] : [];
    let lastCount = 0;

    levelIndex.openCursor().onsuccess = async (evt) => {
        const cursor = evt.target.result;

        if (cursor) {
            lastCount = levelIndex.count();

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