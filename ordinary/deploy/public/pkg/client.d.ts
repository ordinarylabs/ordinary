/* tslint:disable */
/* eslint-disable */
export function registration_start_req(username: string, password: string): RegistrationStartReq;
export function registration_finish_req(username: string, password: string, client_state: Uint8Array, server_message: Uint8Array): RegistrationFinishReq;
export function decrypt_totp_mfa(response: Uint8Array, private_key: Uint8Array, app_name: string, username: string): MfaQrCode;
export function login_start_req(username: string, password: string): LoginStartReq;
export function login_finish_req(username: string, password: string, mfa_code: string, client_state: Uint8Array, server_message: Uint8Array): LoginFinishReq;
export function decrypt_token(response: Uint8Array, session_key: Uint8Array): Uint8Array;
export function access_get_req(refresh_token: Uint8Array, action: number, group_uuid: Uint8Array): Uint8Array;
export class LoginFinishReq {
  private constructor();
  free(): void;
  readonly session_key: Uint8Array;
  readonly request: Uint8Array;
}
export class LoginStartReq {
  private constructor();
  free(): void;
  readonly client_state: Uint8Array;
  readonly request: Uint8Array;
}
export class MfaQrCode {
  private constructor();
  free(): void;
  readonly mfa_code: string;
  readonly qr_code: string;
}
export class RegistrationFinishReq {
  private constructor();
  free(): void;
  readonly private_key: Uint8Array;
  readonly request: Uint8Array;
}
export class RegistrationStartReq {
  private constructor();
  free(): void;
  readonly client_state: Uint8Array;
  readonly request: Uint8Array;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_registrationstartreq_free: (a: number, b: number) => void;
  readonly registrationstartreq_client_state: (a: number) => [number, number];
  readonly registrationstartreq_request: (a: number) => [number, number];
  readonly registration_start_req: (a: number, b: number, c: number, d: number) => [number, number, number];
  readonly __wbg_registrationfinishreq_free: (a: number, b: number) => void;
  readonly registrationfinishreq_private_key: (a: number) => [number, number];
  readonly registrationfinishreq_request: (a: number) => [number, number];
  readonly registration_finish_req: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number];
  readonly __wbg_mfaqrcode_free: (a: number, b: number) => void;
  readonly mfaqrcode_mfa_code: (a: number) => [number, number];
  readonly mfaqrcode_qr_code: (a: number) => [number, number];
  readonly decrypt_totp_mfa: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number];
  readonly __wbg_loginstartreq_free: (a: number, b: number) => void;
  readonly loginstartreq_client_state: (a: number) => [number, number];
  readonly loginstartreq_request: (a: number) => [number, number];
  readonly login_start_req: (a: number, b: number, c: number, d: number) => [number, number, number];
  readonly __wbg_loginfinishreq_free: (a: number, b: number) => void;
  readonly loginfinishreq_session_key: (a: number) => [number, number];
  readonly loginfinishreq_request: (a: number) => [number, number];
  readonly login_finish_req: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => [number, number, number];
  readonly decrypt_token: (a: number, b: number, c: number, d: number) => [number, number, number, number];
  readonly access_get_req: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
  readonly __wbindgen_exn_store: (a: number) => void;
  readonly __externref_table_alloc: () => number;
  readonly __wbindgen_export_2: WebAssembly.Table;
  readonly __wbindgen_free: (a: number, b: number, c: number) => void;
  readonly __wbindgen_malloc: (a: number, b: number) => number;
  readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
  readonly __externref_table_dealloc: (a: number) => void;
  readonly __wbindgen_start: () => void;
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
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
