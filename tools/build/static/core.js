export async function getFlags() {

}

async function refetchAccess() {
    const refresh_token = localStorage.getItem('ORDINARY_REFRESH_TOKEN');

    if (!refresh_token) {
        throw new Error('not logged in.');
    }

    const refresh_token_bytes = new Uint8Array(JSON.parse(refresh_token));
    const exp = new DataView(refresh_token_bytes.buffer).getUint32(0, false);

    if (exp < Math.round(new Date().getTime() / 1000)) {
        throw new Error('refresh token expired.');
    }

    const access_res = await fetch('/access_get', {
        method: 'PUT',
        body: refresh_token_bytes,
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