export const OAT = 'ORDINARY_ACCESS_TOKEN';
export const ORT = 'ORDINARY_REFRESH_TOKEN';

const MIN_EVENT_DELAY_S = 5;
const MAX_EVENT_DELAY_S = 20;
const MAX_EVENT_BUFFER = 100;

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

export function getAppHeaders() {
    return {
        'request-id': crypto.randomUUID(),
        'correlation-id': getCorrelationId(),
    }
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

    console.log(deflateRes);
    console.log(gzipRes);
    console.log(value.length);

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

export async function getReflection(withCookies) {
    const reflection = localStorage.getItem(REFLECTION);

    if (reflection) {
        const json = JSON.parse(reflection);

        if (json.version == '{{ version }}') {
            return json;
        }
    }

    const res = await fetch('/.ordinary/reflection', {
        credentials: withCookies ? 'include' : 'omit',
        headers: getAppHeaders(),
    });
    const json = await res.json();

    localStorage.setItem(REFLECTION, JSON.stringify(json));

    return json;
}

export async function getFlag(flagName, withCookies) {
    const FLAG = `ORDINARY_FLAG_${flagName.toUpperCase()}`;
    const flag = localStorage.getItem(FLAG);

    if (!flag) {
        const reflection = await getReflection(withCookies);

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
        headers: getAppHeaders(),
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

async function triggerEvent(lvl, msg, fields) {
    const maxDelayS = (await getReflection())?.logging?.client?.max_delay ?? MAX_EVENT_DELAY_S;
    const minDelayS = (await getReflection())?.logging?.client?.min_delay ?? MIN_EVENT_DELAY_S;
    const maxBuffer = (await getReflection())?.logging?.client?.max_buffer ?? MAX_EVENT_BUFFER;

    const now = new Date();

    const actualDelayS = Math.floor(Math.random() * (maxDelayS - minDelayS + 1) + minDelayS);
    now.setHours(now.getSeconds() - actualDelayS);

    const tsThreshold = now.toISOString();

    const event = { ts: now.toISOString, lvl, correlation: getCorrelationId(), msg, fields };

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

    let outEvents = [];

    if (lvl == 'error') {
        outEvents.push(event);
    }

    eventsDB.onsuccess = () => {
        const db = evt.eventsDB;

        const eventsStore = db
            .transaction("events", "readwrite")
            .objectStore("events");

        const lvlIndex = eventsStore.index("lvl");

        lvlIndex.openCursor().onsuccess = (evt) => {
            const cursor = evt.target.result;

            if (cursor) {
                if (cursor.ts < tsThreshold) {
                    outEvents.push(cursor);
                    eventsStore.delete(cursor.ts);

                    cursor.continue();
                } else if (lvlIndex.count() > maxBuffer) {
                    outEvents.push(cursor);
                    eventsStore.delete(cursor.ts);

                    cursor.continue();
                }
            }
        };

        if (lvl != 'error') {
            eventsStore.add(event);
        }
    };

    if (outEvents.length > 0) {
        const req = await tryCompress(JSON.stringify(outEvents), 'application/json');

        await fetch(`/events`, {
            method: 'PUT',
            body: req.body,
            headers: {
                ...getAppHeaders(),
                ...req.headers,
            },
        });
    }
}

export const events = {
    trace: (msg, fields) => triggerEvent('trace', msg, fields),
    debug: (msg, fields) => triggerEvent('debug', msg, fields),
    info: (msg, fields) => triggerEvent('info', msg, fields),
    warn: (msg, fields) => triggerEvent('warn', msg, fields),
    error: (msg, fields) => triggerEvent('error', msg, fields),
};