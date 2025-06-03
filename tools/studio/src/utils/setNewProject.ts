
import type { AppConfig } from "ace-builds-internal/lib/app_config";
import {
    build,
    deploy,
    download,
    getConfig,
    installAll,
    newProject,
    update,
    uploadAll,
    writeAll,
} from "../bridge";
import type { Project } from "../types";

export async function setNewProject(newProjPath: string): Promise<Project> {
    const newConfig = await getConfig(newProjPath);

    const port = await deploy(newProjPath);

    update(newProjPath);
    build(newProjPath);
    writeAll(newProjPath);
    uploadAll(newProjPath);
    installAll(newProjPath);

    return { config: newConfig, port, path: newProjPath };
}