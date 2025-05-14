import { invoke } from '@tauri-apps/api/core';
import type { AppConfig } from './types';

export async function getConfig(path): Promise<AppConfig> {
    const value: string = await invoke('get_config', { path });
    return JSON.parse(value) as AppConfig;
}

export async function getAssetPaths(projPath, assetsDirPath): Promise<string> {
    return await invoke('get_assets_paths', { projPath, assetsDirPath });
}

export async function getFileAsString(projPath, filePath): Promise<string> {
    return await invoke('get_file_as_string', { projPath, filePath });
}

export async function getFileAsB64(projPath, filePath): Promise<string> {
    return await invoke('get_file_as_b64', { projPath, filePath });
}