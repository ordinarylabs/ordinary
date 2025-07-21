<script lang="ts">
    import { open } from "@tauri-apps/plugin-dialog";
    import { getContext, onMount } from "svelte";
    import type { Project } from "../types";
    import { deploy, download, patch } from "../bridge";
    import NewProject from "./modals/NewProject.svelte";
    import { setNewProject } from "../utils/setNewProject";
    import Publish from "./icons/Publish.svelte";
    import Download from "./icons/Download.svelte";
    import New from "./icons/New.svelte";
    import Open from "./icons/Open.svelte";
    import { getCurrentWindow } from "@tauri-apps/api/window";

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
        <strong>{project.config?.domain}</strong>
    </div>
    <div class="center"></div>
    <div class="right">
        <button class="outline" onclick={newProjectHandle}>
            New &nbsp;<New />
        </button>
        <button id="open-btn" class="outline" onclick={openProject}>
            Open &nbsp;<Open />
        </button>
        <button class="outline" onclick={downloadProject}>
            Download &nbsp;<Download />
        </button>
        <button onclick={handlePublish}>
            Publish &nbsp;<Publish />
        </button>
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
        height: 65px;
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
        padding-top: 30px;
    }

    .left,
    .center,
    .right {
        width: 33%;
        display: flex;
    }

    strong {
        margin-left: 8px;
    }

    .center {
        justify-content: center;
    }
    .right {
        justify-content: flex-end;
    }

    button {
        display: flex;
        align-items: center;
    }
</style>
