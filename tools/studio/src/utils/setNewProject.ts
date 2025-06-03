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