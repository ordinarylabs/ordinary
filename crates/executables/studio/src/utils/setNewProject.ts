import {
    build,
    deploy,
    getConfig,
    installAll,
    update,
    uploadAll,
    writeAll,
} from "../bridge";
import type { Project } from "../types";

export async function setNewProject(newProjPath: string, port: number): Promise<Project> {
    const newConfig = await getConfig(newProjPath);

    update(newProjPath);

    await build(newProjPath);

    writeAll(newProjPath);
    uploadAll(newProjPath);
    installAll(newProjPath);

    return { config: newConfig, port, path: newProjPath };
}