/* tslint:disable */
/* eslint-disable */

export class LoginFinishReq {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly request: Uint8Array;
    readonly session_key: Uint8Array;
}

export class LoginStartReq {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly client_state: Uint8Array;
    readonly request: Uint8Array;
}

export class RegistrationFinishReq {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly private_key: Uint8Array;
    readonly request: Uint8Array;
}

export class RegistrationStartReq {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly client_state: Uint8Array;
    readonly request: Uint8Array;
}

export function decrypt_token(response: Uint8Array, session_key: Uint8Array): Uint8Array;

export function decrypt_totp_mfa(response: Uint8Array, private_key: Uint8Array, app_name: string, account: string): string;

export function invoke_req(json_str: string, kind_str: string): Uint8Array;

export function invoke_res(kind_str: string, payload: Uint8Array): string;

export function login_finish_req(account: string, password: Uint8Array, mfa_code: Uint8Array, client_state: Uint8Array, server_message: Uint8Array, client_verifier: Uint8Array): LoginFinishReq;

export function login_start_req(account: string, password: Uint8Array): LoginStartReq;

export function registration_finish_req(account: string, password: Uint8Array, client_state: Uint8Array, server_message: Uint8Array): RegistrationFinishReq;

export function registration_start_req(account: string, password: Uint8Array): RegistrationStartReq;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_loginfinishreq_free: (a: number, b: number) => void;
    readonly decrypt_token: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly decrypt_totp_mfa: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly invoke_req: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly invoke_res: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly login_finish_req: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number) => void;
    readonly login_start_req: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly loginfinishreq_request: (a: number, b: number) => void;
    readonly loginfinishreq_session_key: (a: number, b: number) => void;
    readonly registration_finish_req: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly registration_start_req: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly __wbg_registrationfinishreq_free: (a: number, b: number) => void;
    readonly __wbg_registrationstartreq_free: (a: number, b: number) => void;
    readonly __wbg_loginstartreq_free: (a: number, b: number) => void;
    readonly registrationstartreq_client_state: (a: number, b: number) => void;
    readonly registrationfinishreq_request: (a: number, b: number) => void;
    readonly registrationstartreq_request: (a: number, b: number) => void;
    readonly registrationfinishreq_private_key: (a: number, b: number) => void;
    readonly loginstartreq_request: (a: number, b: number) => void;
    readonly loginstartreq_client_state: (a: number, b: number) => void;
    readonly __wbindgen_export: (a: number) => void;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export2: (a: number, b: number) => number;
    readonly __wbindgen_export3: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export4: (a: number, b: number, c: number, d: number) => number;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
