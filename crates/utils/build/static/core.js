export const OAT = 'ORDINARY_ACCESS_TOKEN';
export const ORT = 'ORDINARY_REFRESH_TOKEN';

export const ALG = {
    'Sha512': 'SHA-512',
    'Sha384': 'SHA-384',
    'Sha256': 'SHA-256',
};

export async function getReflection(withCookies) {
    const lsKey = 'ORDINARY_REFLECTION';

    const reflection = localStorage.getItem(lsKey);

    if (reflection) {
        const json = JSON.parse(reflection);

        if (json.version == '{{ version }}') {
            return json;
        }
    }

    const res = await fetch('/.ordinary/reflection', {
        credentials: withCookies ? 'include' : 'omit',
        headers: {
            'request-id': crypto.randomUUID(),
        },
    });
    const json = await res.json();

    localStorage.setItem(lsKey, JSON.stringify(json));

    return json;
}

export async function getFlag(flagName, withCookies) {
    const lsKey = `ORDINARY_FLAG_${flagName.toUpperCase()}`;
    const flag = localStorage.getItem(lsKey);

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
                        localStorage.setItem(lsKey, option.name);
                        return option.name;
                    }
                }
            }
        };
    }

    return flag;
}

async function refetchAccess(reqId, withCookies) {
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
        headers: {
            'request-id': reqId ?? crypto.randomUUID(),
        },
    });

    const token = await access_res.bytes();
    localStorage.setItem(OAT, JSON.stringify([...token]));

    return token;
}

export async function getAccess(reqId, withCookies) {
    const access_token = localStorage.getItem(OAT);

    if (!access_token) {
        return refetchAccess(reqId, withCookies);
    } else {
        const access_token_bytes = new Uint8Array(JSON.parse(access_token));
        const exp = new DataView(access_token_bytes.buffer).getUint32(0, false);

        if (exp < Math.round(new Date().getTime() / 1000)) {
            return refetchAccess(reqId, withCookies);
        }

        return access_token_bytes;
    }
}