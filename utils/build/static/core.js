export async function getFlag(flagName) {
    const flag = localStorage.getItem(`ORDINARY_FLAG_${flagName.toUpperCase()}`);

    if (!flag) {
        const res = await fetch('/.ordinary/reflection');
        const reflection = await res.json();

        for (let i = 0; i < reflection.flags.length; i += 1) {
            const flag = reflection.flags[i];

            if (flag.name == flagName) {
                const select = Math.floor(Math.random() * 101);

                let acc = 0;

                for (let j = 0; j < flag.options.length; j += 1) {
                    const option = flag.options[j];

                    acc += option.percentage;

                    if (acc >= select) {
                        localStorage.setItem(`ORDINARY_FLAG_${flagName.toUpperCase()}`, option.name);
                        return option.name;
                    }
                }
            }
        };
    }

    return flag;
}

async function refetchAccess() {
    const refresh_token = localStorage.getItem('ORDINARY_REFRESH_TOKEN');

    if (!refresh_token) {
        throw new Error('not logged in.');
    }

    const refresh_token_bytes = new Uint8Array(JSON.parse(refresh_token));
    const exp = new DataView(refresh_token_bytes.buffer).getUint32(0, false);

    if (exp < Math.round(new Date().getTime() / 1000)) {
        localStorage.removeItem('ORDINARY_REFRESH_TOKEN');
        localStorage.removeItem('ORDINARY_ACCESS_TOKEN');

        throw new Error('refresh token expired.');
    }

    const access_res = await fetch('/access_get', {
        method: 'PUT',
        body: refresh_token_bytes,
        // todo: make configurable whether cookie should be sent
        credentials: 'include', // needed for cookies
    });

    const token = await access_res.bytes();
    localStorage.setItem('ORDINARY_ACCESS_TOKEN', JSON.stringify([...token]));

    return token;
}

export async function getAccess() {
    const access_token = localStorage.getItem('ORDINARY_ACCESS_TOKEN');

    if (!access_token) {
        return refetchAccess();
    } else {
        const access_token_bytes = new Uint8Array(JSON.parse(access_token));
        const exp = new DataView(access_token_bytes.buffer).getUint32(0, false);

        if (exp < Math.round(new Date().getTime() / 1000)) {
            return refetchAccess();
        }

        return access_token_bytes;
    }
}