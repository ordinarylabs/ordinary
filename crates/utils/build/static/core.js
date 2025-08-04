export const OAT = 'ORDINARY_ACCESS_TOKEN';
export const ORT = 'ORDINARY_REFRESH_TOKEN';

export async function getReflection() {
    const lsKey = 'ORDINARY_REFLECTION';

    const reflection = localStorage.getItem(lsKey);

    if (reflection) {
        // todo: compare versions
        return JSON.parse(reflection);
    }

    const res = await fetch('/.ordinary/reflection');
    const json = await res.json();

    localStorage.setItem(lsKey, json);

    return json;
}

export async function getFlag(flagName) {
    const lsKey = `ORDINARY_FLAG_${flagName.toUpperCase()}`;
    const flag = localStorage.getItem(lsKey);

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
                        localStorage.setItem(lsKey, option.name);
                        return option.name;
                    }
                }
            }
        };
    }

    return flag;
}

async function refetchAccess(get_cookies) {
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
        credentials: get_cookies ? 'include' : 'omit',
    });

    const token = await access_res.bytes();
    localStorage.setItem(OAT, JSON.stringify([...token]));

    return token;
}

export async function getAccess(get_cookies) {
    const access_token = localStorage.getItem(OAT);

    if (!access_token) {
        return refetchAccess(get_cookies);
    } else {
        const access_token_bytes = new Uint8Array(JSON.parse(access_token));
        const exp = new DataView(access_token_bytes.buffer).getUint32(0, false);

        if (exp < Math.round(new Date().getTime() / 1000)) {
            return refetchAccess(get_cookies);
        }

        return access_token_bytes;
    }
}