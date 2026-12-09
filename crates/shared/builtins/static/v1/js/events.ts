// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getCorrelationId, tryCompress } from "./utils";

export const MIN_EVENT_DELAY_S = 5;
export const MAX_EVENT_DELAY_S = 10;
export const MAX_EVENT_BUFFER = 20;
export const MAX_EVENT_BATCH = 15;

export const MEMORY_ID = crypto.randomUUID();

export function getTimezone() {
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

  return `UTC${offset >= 0 ? "+" : ""}${offset}`;
}

export type Level = "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR";
export type Action = "trace" | "debug" | "info" | "warn" | "error";

export function eventsFactory(
  setup: () => Promise<{
    version: string;
    beacon: string;
    client_log: boolean;
    flags?: Record<string, string>;
    max_delay?: number;
    min_delay?: number;
    max_buffer?: number;
    max_batch?: number;
  }>,
): Record<
  Action,
  (msg: string, fields?: Record<string, unknown>) => Promise<void>
> {
  return {
    trace: async (msg, fields) => {
      const {
        client_log,
        beacon,
        version,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      } = await setup();

      await recordEvent(
        client_log,
        "TRACE",
        version,
        beacon,
        msg,
        fields,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
    debug: async (msg, fields) => {
      const {
        client_log,
        beacon,
        version,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      } = await setup();

      await recordEvent(
        client_log,
        "DEBUG",
        version,
        beacon,
        msg,
        fields,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
    info: async (msg, fields) => {
      const {
        client_log,
        beacon,
        version,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      } = await setup();

      await recordEvent(
        client_log,
        "INFO",
        version,
        beacon,
        msg,
        fields,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
    warn: async (msg, fields) => {
      const {
        client_log,
        beacon,
        version,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      } = await setup();

      await recordEvent(
        client_log,
        "WARN",
        version,
        beacon,
        msg,
        fields,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
    error: async (msg, fields) => {
      const {
        client_log,
        beacon,
        version,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      } = await setup();

      await recordEvent(
        client_log,
        "ERROR",
        version,
        beacon,
        msg,
        fields,
        flags,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
  };
}

interface ClientEvent {
  ts: string;
  tz: string;
  lvl: Level;
  v: string;
  cid: string;
  mid: string;
  p: string;
  q: string | null;
  f: string | null;
  fld: Record<string, unknown> | null;
  flg: Record<string, string> | null;
  msg: string;
}

const EVENTS = "events";
const LEVEL = "lvl";

async function recordEvent(
  client_log: boolean,
  level: Level,
  version: string,
  beaconRoute: string,
  message: string,
  fields?: Record<string, unknown>,
  flags?: Record<string, string>,
  max_delay?: number,
  min_delay?: number,
  max_buffer?: number,
  max_batch?: number,
) {
  const now = new Date();

  // converts to microseconds
  const timestamp = now.toISOString().slice(0, -1) + "000Z";

  const event: ClientEvent = {
    ts: timestamp,
    tz: getTimezone(),
    lvl: level,
    v: version,
    cid: getCorrelationId(),
    mid: MEMORY_ID,
    p: location.pathname,
    q: location.search ? location.search.slice(1) : null,
    f: location.hash ? location.hash : null,
    fld: fields ?? null,
    flg: Object.getOwnPropertyNames(flags ?? {}).length
      ? (flags ?? null)
      : null,
    msg: message,
  };

  (Object.keys(event) as (keyof ClientEvent)[]).forEach((key) => {
    if (event[key] == null || event[key] == undefined) {
      delete event[key];
    }

    if (key === "fld" && event[key] !== null && event[key] !== undefined) {
      Object.keys(event[key]).forEach((fldKey) => {
        if (event[key]?.[fldKey] == null || event[key]?.[fldKey] == undefined) {
          delete event[key]?.[fldKey];
        }
      });
    }
  });

  if (client_log) {
    const evt = JSON.stringify(event);
    switch (level) {
      case "TRACE": {
        console.trace(evt);
        break;
      }
      case "DEBUG": {
        console.debug(evt);
        break;
      }
      case "INFO": {
        console.info(evt);
        break;
      }
      case "WARN": {
        console.warn(evt);
        break;
      }
      case "ERROR": {
        console.error(evt);
        break;
      }
      default: {
        console.log(evt);
        break;
      }
    }
  }

  const eventsDB = indexedDB.open("OrdinaryEvents", 1);

  eventsDB.onerror = (evt) => {
    console.error(evt);
  };

  eventsDB.onupgradeneeded = () => {
    const db = eventsDB.result;

    const eventsStore = db.createObjectStore(EVENTS, {
      keyPath: "ts",
      autoIncrement: true,
    });

    eventsStore.createIndex(LEVEL, LEVEL, { unique: false });
  };

  eventsDB.onsuccess = () => {
    const db = eventsDB.result;

    if (level === "ERROR") {
      flushEvents(
        db,
        beaconRoute,
        event,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    } else {
      const eventsStore = db
        .transaction(EVENTS, "readwrite")
        .objectStore(EVENTS);

      eventsStore.add(event);
      flushEventsDelayed(
        db,
        beaconRoute,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    }
  };
}

let eventFlushTimeout: null | number = null;

async function flushEventsDelayed(
  db: IDBDatabase,
  beaconRoute: string,
  max_delay?: number,
  min_delay?: number,
  max_buffer?: number,
  max_batch?: number,
) {
  if (eventFlushTimeout) clearTimeout(eventFlushTimeout);

  eventFlushTimeout = setTimeout(
    () => {
      flushEvents(
        db,
        beaconRoute,
        undefined,
        max_delay,
        min_delay,
        max_buffer,
        max_batch,
      );
    },
    (await getActualDelayS(max_delay, min_delay)) * 1000,
  );
}

async function getActualDelayS(max_delay?: number, min_delay?: number) {
  const maxDelayS = max_delay ?? MAX_EVENT_DELAY_S;
  const minDelayS = min_delay ?? MIN_EVENT_DELAY_S;

  return Math.floor(Math.random() * (maxDelayS - minDelayS + 1) + minDelayS);
}

async function flushEvents(
  db: IDBDatabase,
  beaconRoute: string,
  immediate?: ClientEvent,
  max_delay?: number,
  min_delay?: number,
  max_buffer?: number,
  max_batch?: number,
) {
  const maxBuffer = max_buffer ?? MAX_EVENT_BUFFER;
  const maxBatch = max_batch ?? MAX_EVENT_BATCH;

  const actualDelayS = await getActualDelayS(max_delay, min_delay);

  const now = new Date();
  now.setHours(now.getSeconds() - actualDelayS);
  const tsThreshold = now.toISOString();

  const eventsStore = db.transaction(EVENTS, "readwrite").objectStore(EVENTS);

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

      if (
        cursor.value.ts < tsThreshold ||
        lastCount > maxBuffer ||
        outEvents.length < maxBatch
      ) {
        outEvents.push(cursor.value);
        eventsStore.delete(cursor.primaryKey);

        cursor.continue();
        return;
      }
    }

    if (outEvents.length) {
      const req = await tryCompress(
        JSON.stringify(outEvents),
        "application/json",
        true,
      );

      if (navigator.sendBeacon) {
        navigator.sendBeacon(beaconRoute, req.body);
      }

      if (lastCount)
        await flushEventsDelayed(
          db,
          beaconRoute,
          max_delay,
          min_delay,
          max_buffer,
          max_batch,
        );
    }
  };
}
