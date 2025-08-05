export const OAT = 'ORDINARY_ACCESS_TOKEN';
export const ORT = 'ORDINARY_REFRESH_TOKEN';

const MIN_EVENT_DELAY_S = 5;
const MAX_EVENT_DELAY_S = 10;
const MAX_EVENT_BUFFER = 20;
const MAX_EVENT_BATCH = 15;

export const ALG = {
    // 'Sha512': 'SHA-512',
    // 'Sha384': 'SHA-384',
    'Sha256': 'SHA-256',
};

const REFLECTION = 'ORDINARY_REFLECTION';
const CORRELATION = 'ORDINARY_CORRELATION_ID';

function getCorrelationId() {
    const correlationId = sessionStorage.getItem(CORRELATION);

    if (correlationId) {
        return correlationId;
    }

    const newCorrelationId = crypto.randomUUID();
    sessionStorage.setItem(CORRELATION, newCorrelationId);

    return newCorrelationId;
}

export async function getHeaders({
    cookies = true,
    requestId = true,
    correlationId = true,
    authorization = false,
} = {}) {
    const token = await getAccess(cookies);

    return {
        ...(requestId ? { 'request-id': crypto.randomUUID() } : {}),
        ...(correlationId ? { 'correlation-id': getCorrelationId() } : {}),
        ...(authorization ? { 'authorization': `Ordinary ${await base64encode(token)}` } : {}),
    }
}

export async function getReflection() {
    const reflection = localStorage.getItem(REFLECTION);

    if (reflection) {
        // todo: decompress
        const json = JSON.parse(atob(reflection));

        if (json.version == '{{ version }}') {
            return json;
        }
    }

    const res = await fetch('/.ordinary/reflection', {
        headers: getHeaders(),
    });
    const json = await res.json();

    // todo: compress
    localStorage.setItem(REFLECTION, await base64encode(JSON.stringify(json)));

    return json;
}

export async function getFlag(flagName) {
    const FLAG = `ORDINARY_FLAG_${flagName.toUpperCase()}`;
    const flag = localStorage.getItem(FLAG);

    if (!flag) {
        const reflection = await getReflection();

        for (let i = 0; i < reflection.flags.length; i += 1) {
            const flag = reflection.flags[i];

            if (flag.name == flagName) {
                const select = Math.floor(Math.random() * 101);

                let acc = 0;

                for (let j = 0; j < flag.options.length; j += 1) {
                    const option = flag.options[j];

                    acc += option.percentage;

                    if (acc >= select) {
                        localStorage.setItem(FLAG, option.name);
                        return option.name;
                    }
                }
            }
        };
    }

    return flag;
}

async function base64encode(value) {
    const string = (await new Promise((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result);

        reader.readAsDataURL(new Blob([value]));
    })).split('base64,')[1];

    return string;
}

export async function tryCompress(value, mime) {
    const blob = new Blob([value], { type: mime });

    const deflate = (new Response(blob.stream().pipeThrough(
        new CompressionStream('deflate'),
    ))).bytes();

    const gzip = (new Response(blob.stream().pipeThrough(
        new CompressionStream('gzip'),
    ))).bytes()

    const [deflateRes, gzipRes] = await Promise.all([deflate, gzip]);

    if (gzipRes.length <= deflateRes.length && gzipRes.length < value.length) {
        return {
            body: gzipRes,
            headers: {
                'content-encoding': 'gzip',
                'content-type': mime
            },
        }
    } else if (deflateRes.length < gzipRes.length && deflateRes.length < value.length) {
        return {
            body: deflateRes,
            headers: {
                'content-encoding': 'deflate',
                'content-type': mime
            },
        }
    } else {
        return {
            body: value,
            headers: {
                'content-type': mime
            },
        }
    }
}

async function refetchAccess(withCookies) {
    const refresh_token = localStorage.getItem(ORT);

    if (!refresh_token) {
        throw new Error('not logged in.');
    }

    const refresh_token_bytes = new Uint8Array(JSON.parse(refresh_token));
    const exp = new DataView(refresh_token_bytes.buffer).getUint32(0, false);

    if (exp < Math.round(new Date().getTime() / 1000)) {
        localStorage.removeItem(ORT);
        localStorage.removeItem(OAT);

        throw new Error('refresh token expired.');
    }

    const access_res = await fetch('/access_get', {
        method: 'PUT',
        body: refresh_token_bytes,
        credentials: withCookies ? 'include' : 'omit',
        headers: getHeaders(),
    });

    const token = await access_res.bytes();
    localStorage.setItem(OAT, JSON.stringify([...token]));

    return token;
}

export async function getAccess(withCookies) {
    const access_token = localStorage.getItem(OAT);

    if (!access_token) {
        return refetchAccess(withCookies);
    } else {
        const access_token_bytes = new Uint8Array(JSON.parse(access_token));
        const exp = new DataView(access_token_bytes.buffer).getUint32(0, false);

        if (exp < Math.round(new Date().getTime() / 1000)) {
            return refetchAccess(withCookies);
        }

        return access_token_bytes;
    }
}

async function getActualDelayS() {
    const maxDelayS = (await getReflection())?.logging?.client?.max_delay ?? MAX_EVENT_DELAY_S;
    const minDelayS = (await getReflection())?.logging?.client?.min_delay ?? MIN_EVENT_DELAY_S;

    return Math.floor(Math.random() * (maxDelayS - minDelayS + 1) + minDelayS);
}

let eventFlushTimeout = null;

async function flushEventsDelayed(db) {
    if (eventFlushTimeout) clearTimeout(eventFlushTimeout);

    eventFlushTimeout = setTimeout(() => {
        flushEvents(db);
    }, (await getActualDelayS()) * 1000);
}

async function flushEvents(db, immediate) {
    const maxBuffer = (await getReflection())?.logging?.client?.max_buffer ?? MAX_EVENT_BUFFER;
    const maxBatch = (await getReflection())?.logging?.client?.max_buffer ?? MAX_EVENT_BATCH;

    const actualDelayS = await getActualDelayS();

    const now = new Date();
    now.setHours(now.getSeconds() - actualDelayS);
    const tsThreshold = now.toISOString();

    const eventsStore = db
        .transaction("events", "readwrite")
        .objectStore("events");

    const lvlIndex = eventsStore.index("lvl");

    const outEvents = immediate ? [immediate] : [];
    let lastCount = 0;

    lvlIndex.openCursor().onsuccess = async (evt) => {
        const cursor = evt.target.result;

        if (cursor) {
            lastCount = lvlIndex.count();

            if (cursor.value.ts < tsThreshold || lastCount > maxBuffer || outEvents.length < maxBatch) {
                outEvents.push(cursor.value);
                eventsStore.delete(cursor.primaryKey);

                cursor.continue();
                return;
            }
        }

        const stringifiedEvents = JSON.stringify(outEvents);
        console.log(stringifiedEvents);

        const req = await tryCompress(
            JSON.stringify(outEvents),
            'application/json'
        );

        await fetch(`/events`, {
            method: 'PUT',
            body: req.body,
            headers: {
                ...getHeaders(),
                ...req.headers,
            },
        });

        if (lastCount) flushEventsDelayed(db);
    };
}

async function recordEvent(lvl, msg, fields = {}) {
    const now = new Date();
    const event = {
        ts: now.toISOString(),
        lvl,
        path: window.location.pathname,
        correlation: getCorrelationId(),
        fields,
        msg,
    };

    const eventsDB = window.indexedDB.open("OrdinaryEvents", 1);

    eventsDB.onerror = (evt) => {
        console.error(evt);
    };

    eventsDB.onupgradeneeded = (evt) => {
        const db = evt.target.result;

        const eventsStore = db.createObjectStore(
            "events",
            { keyPath: "ts", autoIncrement: true }
        );

        eventsStore.createIndex("lvl", "lvl", { unique: false });
    };

    eventsDB.onsuccess = (evt) => {
        const db = evt.target.result;

        if (lvl == 'error') {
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

export const events = {
    trace: (msg, fields) => recordEvent('trace', msg, fields),
    debug: (msg, fields) => recordEvent('debug', msg, fields),
    info: (msg, fields) => recordEvent('info', msg, fields),
    warn: (msg, fields) => recordEvent('warn', msg, fields),
    error: (msg, fields) => recordEvent('error', msg, fields),
};