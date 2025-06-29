<script lang="ts">
    import { open } from "@tauri-apps/plugin-dialog";
    import { getContext } from "svelte";
    import type { Project } from "../types";
    import { download } from "../bridge";
    import NewProject from "./modals/NewProject.svelte";
    import { setNewProject } from "../utils/setNewProject";
    import Publish from "./icons/Publish.svelte";
    import Download from "./icons/Download.svelte";
    import New from "./icons/New.svelte";
    import Open from "./icons/Open.svelte";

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
            const project = await setNewProject(newProjPath);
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
</script>

{#if showNewProjectModal.show}
    <NewProject bind:showNewProjectModal></NewProject>
{/if}

<header>
    <div class="left">
        <svg
            id="logo"
            data-name="Layer 2"
            xmlns="http://www.w3.org/2000/svg"
            viewBox="0 0 81.75 63.25"
        >
            <defs>
                <style>
                    .cls-1 {
                        fill: #ca483b;
                    }

                    .cls-2 {
                        fill: #e0a94c;
                    }

                    .cls-3 {
                        fill: #33677f;
                    }

                    .cls-4 {
                        opacity: 0;
                        stroke-width: 7.75px;
                    }

                    .cls-4,
                    .cls-5 {
                        fill: none;
                        stroke: #231f20;
                        stroke-miterlimit: 10;
                    }

                    .cls-6 {
                        fill: #4b989e;
                    }

                    .cls-5 {
                        stroke-width: 5.81px;
                    }
                </style>
            </defs>
            <g id="Layer_1-2" data-name="Layer 1">
                <g>
                    <g>
                        <rect
                            class="cls-1"
                            x="19.39"
                            y="19.42"
                            width="61.49"
                            height="6.14"
                            transform="translate(17.96 -22.05) rotate(30)"
                        />
                        <rect
                            class="cls-2"
                            x="6.89"
                            y="25.31"
                            width="77.85"
                            height="6.14"
                            transform="translate(20.33 -19.1) rotate(30)"
                        />
                        <rect
                            class="cls-6"
                            x="-4.55"
                            y="30.84"
                            width="90.84"
                            height="6.14"
                            transform="translate(22.43 -15.89) rotate(30)"
                        />
                        <rect
                            class="cls-3"
                            x="5.63"
                            y="37.88"
                            width="65.85"
                            height="6.14"
                            transform="translate(25.64 -13.79) rotate(30)"
                        />
                    </g>
                    <g>
                        <polygon
                            class="cls-4"
                            points="67.66 18.05 44.15 4.47 20.64 18.05 20.64 45.2 44.15 58.77 67.66 45.2 67.66 18.05"
                        />
                        <polygon
                            class="cls-5"
                            points="67.66 18.05 44.15 4.47 20.64 18.05 20.64 45.2 44.15 58.77 67.66 45.2 67.66 18.05"
                        />
                    </g>
                </g>
            </g>
        </svg>
    </div>
    <strong class="center">
        {project.config?.domain}
    </strong>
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
    .left,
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

    button {
        display: flex;
        align-items: center;
    }
</style>
