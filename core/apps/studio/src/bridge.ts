// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

/* eslint-disable @typescript-eslint/no-explicit-any */

import {invoke} from '@tauri-apps/api/core';
import type {OrdinaryConfig, ContentObject, HostComponent, LogLine, AccountMeta, Field} from './types';

export async function newProject(projPath: string, domain: string): Promise<number> {
    return await invoke('new_project', {projPath, domain});
}

export async function newTemplate(projPath: string, name: string, route: string, mime: string): Promise<number> {
    return await invoke('new_template', {projPath, name, route, mime});
}

export async function newContentDef(projPath: string, name: string, fields: Field[]): Promise<number> {
    return await invoke('new_content_def', {projPath, name, fields: JSON.stringify(fields)});
}

export async function editContentDef(projPath: string, idx: number, name: string, fields: Field[]): Promise<number> {
    return await invoke('edit_content_def', {projPath, idx, name, fields: JSON.stringify(fields)});
}

export async function newContentObj(projPath: string, objectJson: ContentObject) {
    await invoke('new_content_obj', {projPath, objectJson: JSON.stringify(objectJson)});
}

export async function editContentObj(projPath: string, objectJson: ContentObject) {
    await invoke('edit_content_obj', {projPath, objectJson: JSON.stringify(objectJson)});
}

export async function deleteContentObj(projPath: string, instanceOf: string, uuid: string) {
    await invoke('delete_content_obj', {projPath, instanceOf, uuid});
}

export async function getConfig(path: string): Promise<OrdinaryConfig> {
    const value: string = await invoke('get_config', {path});
    return JSON.parse(value) as OrdinaryConfig;
}

export async function checkForInstalledComponents(): Promise<Set<HostComponent>> {
    return new Set(await invoke('check_for_installed_components'));
}

export async function installRustToolchain() {
    await invoke('install_rust_toolchain');
}

export async function installWasmOpt() {
    await invoke('install_wasm_opt');
}

export async function installJsToolchain() {
    await invoke('install_js_toolchain');
}

export async function build(projPath: string): Promise<void> {
    await invoke('build', {projPath});
}

export async function listAccounts(): Promise<AccountMeta[]> {
    const accounts: string = await invoke('list_accounts');
    return JSON.parse(accounts) as AccountMeta[];
}

export async function register(val: {
    host: string,
    account: string,
    password: string,
    inviteToken: string
}): Promise<{
    qrCodeSvg: string,
    recoveryCodes: RegExpMatchArray
}> {
    const {
        host,
        account,
        password,
        inviteToken
    } = val;

    const result: string = await invoke('register', {domainAccountPasswordInviteCode: [host, account, password, inviteToken]});

    const [qrCodeSvg, recoveryCodesStr] = result.split("__")

    const recoveryCodes = recoveryCodesStr.match(/.{1,11}/g);

    if (recoveryCodes == null) {
        throw new Error("invalid recovery codes");
    }

    return {
        qrCodeSvg,
        recoveryCodes,
    }
}

export async function login(val?: {
    host: string,
    account: string,
    password: string,
    mfaCode: string
}): Promise<void> {
    if (val != undefined) {
        const {
            host,
            account,
            password,
            mfaCode
        } = val

        await invoke('login', {domainAccountPasswordMfaCode: [host, account, password, mfaCode]});
    } else {
        await invoke('login', {domainAccountPasswordMfaCode: undefined});
    }
}

export async function deploy(projPath: string): Promise<number> {
    return await invoke('deploy', {projPath});
}

export async function patch(projPath: string): Promise<number> {
    return await invoke('patch', {projPath});
}

export async function kill(projPath: string): Promise<void> {
    return await invoke('kill', {projPath});
}

export async function appAccountsList(projPath: string): Promise<any[]> {
    const accountsJson: string = await invoke('app_accounts_list', {projPath});
    return JSON.parse(accountsJson) as any[];
}

export async function itemsList(projPath: string, modelName: string): Promise<any[]> {
    const itemsJson: string = await invoke('items_list', {projPath, modelName});
    return JSON.parse(itemsJson) as any[];
}

export async function write(projPath: string, assetPath: string): Promise<void> {
    await invoke('write', {projPath, assetPath});
}

export async function writeAll(projPath: string): Promise<void> {
    await invoke('write_all', {projPath});
}

export async function upload(projPath: string, templateName: string): Promise<void> {
    await invoke('upload', {projPath, templateName});
}

export async function uploadAll(projPath: string): Promise<void> {
    await invoke('upload_all', {projPath});
}

export async function install(projPath: string, actionName: string): Promise<void> {
    await invoke('install', {projPath, actionName});
}

export async function installAll(projPath: string): Promise<void> {
    await invoke('install_all', {projPath});
}

export async function update(projPath: string): Promise<void> {
    await invoke('update', {projPath});
}

export async function publish(projPath: string, account: AccountMeta): Promise<void> {
    await invoke('publish', {projPath, account: JSON.stringify(account)});
}

export async function appLogs(projPath: string, query: string): Promise<LogLine[]> {
    const jsonLogs: string = await invoke('app_logs', {projPath, query});

    try {
        return JSON.parse(jsonLogs) as any[];
    } catch (err) {
        console.error(err, jsonLogs);
        return [];
    }
}


export async function download(projPath: string, port: number, destination: string) {
    await invoke('download', {projPath, port, destination});
}

export async function getAssetPaths(projPath: string, assetsDirPath: string): Promise<string> {
    return await invoke('get_assets_paths', {projPath, assetsDirPath});
}

export async function getFileAsString(projPath: string, filePath: string): Promise<string> {
    return await invoke('get_file_as_string', {projPath, filePath});
}

export async function writeStringToFile(projPath: string, filePath: string, value: string): Promise<void> {
    await invoke('write_string_to_file', {projPath, filePath, value});
}

export async function getFileAsB64(projPath: string, filePath: string): Promise<string> {
    return await invoke('get_file_as_b64', {projPath, filePath});
}