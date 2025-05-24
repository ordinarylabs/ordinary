export async function login(
    username,
    password,
    mfa_code,
) {
    const start_req = login_start_req(username, password);

    const start_res = await fetch('/login_start', {
        method: 'PUT',
        body: start_req.request,
    });
    const server_message = await start_res.bytes();

    const finish_req = login_finish_req(
        username, password, mfa_code, start_req.client_state, server_message
    );

    const finish_res = await fetch('/login_finish', {
        method: 'PUT',
        body: finish_req.request,
    });
    const encrypted_token = await finish_res.bytes();

    const refresh_token = decrypt_token(encrypted_token, finish_req.session_key);
    localStorage.setItem('ORDINARY_REFRESH_TOKEN', JSON.stringify([...refresh_token]));

    return refresh_token;
}

/// todo list the elements that need to be on the page
export function setupLoginForm(onLoginComplete) {
    const loginForm = document.getElementById('login-form');

    loginForm.addEventListener('submit', async (e) => {
        e.preventDefault();

        const username = loginForm.elements['login-username'].value;
        const password = loginForm.elements['login-password'].value;
        const mfa_code = loginForm.elements['login-mfa-code'].value;

        try {
            await login(username, password, mfa_code);
            onLoginComplete();
        } catch (err) {
            console.error(err);
        }
    });
}

export async function register(
    username,
    password,
    app_name,
) {
    const start_req = registration_start_req(username, password);

    const start_res = await fetch('/registration_start', {
        method: 'PUT',
        body: start_req.request,
    });
    const server_message = await start_res.bytes();

    const finish_req = registration_finish_req(
        username, password, start_req.client_state, server_message
    );

    const finish_res = await fetch('/registration_finish', {
        method: 'PUT',
        body: finish_req.request,
    });
    const encrypted_totp_mfa = await finish_res.bytes();

    const mfa_qr_code = decrypt_totp_mfa(encrypted_totp_mfa, finish_req.private_key, app_name, username);

    return mfa_qr_code;
}

export async function confirm_mfa(
    username,
    password,
    mfa_code,
) {
    await login(username, password, mfa_code);
}

/// todo list the elements that need to be on the page
export function setupRegisterForm(app_name, onRegComplete, onMFAConfirm) {
    const registrationForm = document.getElementById('register-form');
    const qrCodeImg = document.getElementById('register-qr-code');
    const mfaConfirmForm = document.getElementById('register-mfa-confirm-form');

    registrationForm.addEventListener('submit', async (e) => {
        e.preventDefault();

        const username = registrationForm.elements['register-username'].value;
        const password = registrationForm.elements['register-password'].value;

        try {
            qrCodeImg.src = `data:image/png;base64, ${await register(username, password, app_name)}`;
            onRegComplete();
        } catch (err) {
            console.error(err);
        }
    });

    mfaConfirmForm.addEventListener('submit', async (e) => {
        e.preventDefault();
    
        const username = registrationForm.elements['register-username'].value;
        const password = registrationForm.elements['register-password'].value;
        const mfa_code = mfaConfirmForm.elements['register-mfa-code'].value;
    
        try {
            await confirm_mfa(username, password, mfa_code);
            onMFAConfirm();
        } catch (err) {
            console.error(err);
        }
    });
}
