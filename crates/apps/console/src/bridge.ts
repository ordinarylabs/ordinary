/* eslint-disable @typescript-eslint/no-explicit-any */

import {invoke} from '@tauri-apps/api/core';
import type {AppConfig, ContentObject, HostComponent, LogLine} from './types';

export async function newProject(projPath: string, domain: string): Promise<number> {
    return await invoke('new_project', {projPath, domain});
}

export async function newTemplate(projPath: string, name: string, route: string, mime: string, callCache: string): Promise<number> {
    return await invoke('new_template', {projPath, name, route, mime, callCache});
}

export async function newContentDef(projPath: string, name: string): Promise<number> {
    return await invoke('new_content_def', {projPath, name});
}

export async function newContentObj(projPath: string, objectJson: ContentObject) {
    await invoke('new_content_obj', {projPath, objectJson: JSON.stringify(objectJson)});
}

export async function getConfig(path: string): Promise<AppConfig> {
    const value: string = await invoke('get_config', {path});
    return JSON.parse(value) as AppConfig;
}

export async function checkForInstalledComponents(): Promise<Set<HostComponent>> {
    return new Set(await invoke('check_for_installed_components'));
}

export async function installRustToolchain() {
    await invoke('install_rust_toolchain');
}

export async function installWasmBindgenCli() {
    await invoke('install_wasm_bindgen');
}

export async function installWasmOpt() {
    await invoke('install_wasm_opt');
}

export async function installOrdinaryd() {
    await invoke('install_ordinaryd');
}

export async function installJsToolchain() {
    await invoke('install_js_toolchain');
}

export async function build(projPath: string): Promise<void> {
    await invoke('build', {projPath});
}

export async function listServers(): Promise<string[]> {
    return await invoke('list_servers');
}

export async function register(domainAccountPasswordInviteCode?: [string, string, string, string]): Promise<void> {
    await invoke('register', {domainAccountPasswordInviteCode});
}

export async function login(domainAccountPasswordMfaCode?: [string, string, string, string]): Promise<void> {
    await invoke('login', {domainAccountPasswordMfaCode});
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

export async function itemsList(projPath: string, modelIdx: number): Promise<any[]> {
    const itemsJson: string = await invoke('items_list', {projPath, modelIdx});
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