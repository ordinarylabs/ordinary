<script lang="ts">
    import { open } from "@tauri-apps/plugin-dialog";
    import { getContext, onMount } from "svelte";
    import type { Project } from "../types";
    import { deploy, download } from "../bridge";
    import NewProject from "./modals/NewProject.svelte";
    import { setNewProject } from "../utils/setNewProject";
    import { getCurrentWindow } from "@tauri-apps/api/window";
    import Server from "./icons/Server.svelte";
    import Account from "./icons/Account.svelte";
    import ProjectIcon from "./icons/Project.svelte";
    import Preview from "./icons/Preview.svelte";
    import Git from "./icons/Git.svelte";

    const { setProject, project } = getContext("project") as {
        project: Project;
        setProject(params: Project): void;
    };

    let showNewProjectModal = $state({ show: false });

    async function openProject() {
        // todo: should also be able to open a project from a git repo by cloning it down
        const file = await open({
            multiple: false,
            directory: false,
            filters: [
                {
                    name: "ordinary",
                    extensions: ["json"],
                },
            ],
        });

        if (file) {
            const newProjPath = file.replace("/ordinary.json", "");
            const port = await deploy(newProjPath);
            const project = await setNewProject(newProjPath, port);
            setProject(project);
        }
    }

    function newProjectHandle() {
        showNewProjectModal.show = true;
    }

    async function downloadProject() {
        if (project.path && project.port && project.config) {
            const directory = await open({
                multiple: false,
                directory: true,
            });

            if (directory) {
                download(
                    project.path,
                    project.port,
                    // todo: don't just use forward slash
                    `${directory}/${project.config.domain}/static`,
                );
            }
        }
    }

    async function handlePublish() {
        // ?? if it is a git project, it will publish to a git repository,
        // ?? and the user will specify the branch before "publishing."
        // ?? it will also allow them to inspect upstream changes in a diff
        // ?? and handle any conflicts before publishing to their branch.
        // ?? this is how we get the designer-user integrated with the developer
        // ?? persona.
        //
        // ?? if it is not a git project, they have the option to make it a git
        // ?? project and specify a remote.
        //
        // ?? if it is not a git project, this will also give you the option to
        // ?? push directly to a deployment server. This is useful for users who
        // ?? don't want to use git and are creating static sites or blogs and just
        // ?? want to "hit send."
        //
        // ?? should also be able to "publish as sample" to a sample catalog
    }

    let headerElement: HTMLHeadElement;

    onMount(() => {
        const appWindow = getCurrentWindow();

        headerElement.addEventListener("mousedown", (e) => {
            if (e.buttons === 1) {
                e.detail === 2
                    ? appWindow.toggleMaximize()
                    : appWindow.startDragging();
            }
        });
    });
</script>

{#if showNewProjectModal.show}
    <NewProject bind:showNewProjectModal></NewProject>
{/if}

<header bind:this={headerElement}>
    <div class="mac-traffic-lights">
        <span></span><span></span><span></span>
    </div>
    <div class="left">
        <div class="select">
            <span class="select-icon"><Server /></span>
            <select>
                <option>localhost</option>
            </select>
        </div>
        <div class="select">
            <span class="select-icon"><Account /></span>
            <select>
                <option>root</option>
            </select>
        </div>
        <div class="select">
            <span class="select-icon"><ProjectIcon /></span>
            <select>
                <option>{project.config?.domain}</option>
            </select>
        </div>
    </div>
    <div class="center"></div>
    <div class="right">
        <button
            id="preview"
            aria-label="Preview"
            title="Preview"
            class="outline"
            ><Preview />
        </button>
        <!-- ?? disabled when project is not attached to a git repository -->
        <button
            disabled={true}
            aria-label="Git"
            title="Git"
            id="git"
            class="outline"><Git /></button
        >
        <!-- 
            ?? set to disabled when localhost is selected, or the account does
            ?? not have deploy permissions.
        -->
        <button
            disabled={true}
            aria-label="Deploy"
            title="Deploy"
            id="deploy"
            onclick={handlePublish}>Deploy</button
        >
    </div>
</header>

<style>
    header > div {
        display: flex;
        align-items: center;
    }

    header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        height: 40px;
        border-bottom: 1px solid lightgrey;
        padding: 0 4px;
    }

    .mac-traffic-lights {
        position: fixed;
        top: 13px;
        left: 13px;
    }
    .mac-traffic-lights > span {
        width: 13px;
        height: 13px;
        border-radius: 100%;
        background-color: lightgrey;
        margin-right: 7px;
    }

    .left {
        padding-left: 70px;
        width: calc(33% - 70px);
        display: flex;
        align-items: center;
        column-gap: 4px;
    }

    select {
        appearance: none;
        margin: 0;
        padding: 6px 14px 6px 22px;
        border-radius: 5px;
        background-color: transparent;
        border: none;
        outline: none;
        grid-area: select;
    }

    .select {
        cursor: pointer;
        display: grid;
        grid-template-areas: "select";
        align-items: center;
        padding: 2px 6px;
        border-radius: 5px;
    }

    .select-icon {
        grid-area: select;
        justify-self: start;
        margin-top: 5px;
    }

    .select::after {
        grid-area: select;
        justify-self: end;
        content: "▲";
        color: black;
        font-size: 9px;
        rotate: 180deg;
        padding-bottom: 2px;
    }

    option {
        display: flex;
        align-items: center;
    }

    .center,
    .right {
        width: 33%;
        display: flex;
    }

    .center {
        justify-content: center;
    }
    .right {
        justify-content: flex-end;
    }

    .right > button {
        padding: 8px 5px;
    }

    #git,
    #preview {
        border: none;
    }

    button {
        display: flex;
        align-items: center;
    }

    #deploy {
        font-weight: 600;
        padding: 7px 13px;
        margin-left: 6px;
        font-size: 12px;
    }
</style>
