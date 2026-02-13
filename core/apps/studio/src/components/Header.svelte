<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {open} from "@tauri-apps/plugin-dialog";
    import {getContext, onMount} from "svelte";
    import type {Project} from "../types";
    import {deploy, download} from "../bridge";
    import NewProject from "./modals/NewProject.svelte";
    import {setNewProject} from "../utils/setNewProject";
    import {getCurrentWindow} from "@tauri-apps/api/window";
    import Server from "./icons/Server.svelte";
    import Account from "./icons/Account.svelte";
    import ApplicationIcon from "./icons/Application.svelte";
    import Preview from "./icons/Preview.svelte";
    import Git from "./icons/Git.svelte";

    const {setProject, project} = getContext("project") as {
        project: Project;
        setProject(params: Project): void;
    };

    let showNewProjectModal = $state({show: false});

    // eslint-disable-next-line @typescript-eslint/no-unused-vars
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

    // eslint-disable-next-line @typescript-eslint/no-unused-vars
    function newProjectHandle() {
        showNewProjectModal.show = true;
    }

    // eslint-disable-next-line @typescript-eslint/no-unused-vars
    async function downloadProject() {
        if (project.path && project.port && project.config) {
            const directory = await open({
                multiple: false,
                directory: true,
            });

            if (directory) {
                // noinspection ES6MissingAwait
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

    let showServerDropdown = $state(false);
    let showAccountDropdown = $state(false);
    let showApplicationDropdown = $state(false);

    function toggleServerDropdown() {
        showServerDropdown = !showServerDropdown;
        showAccountDropdown = false;
        showApplicationDropdown = false;
    }

    function toggleAccountDropdown() {
        showAccountDropdown = !showAccountDropdown;
        showServerDropdown = false;
        showApplicationDropdown = false;
    }

    function toggleApplicationDropdown() {
        showApplicationDropdown = !showApplicationDropdown;
        showServerDropdown = false;
        showAccountDropdown = false;
    }

    function hideDropdowns() {
        showServerDropdown = false;
        showAccountDropdown = false;
        showApplicationDropdown = false;
    }

    let headerElement: HTMLHeadElement;

    onMount(() => {
        const appWindow = getCurrentWindow();

        headerElement.addEventListener("mousedown", (e) => {
            if (e.buttons === 1) {
                if (e.detail === 2) {
                    appWindow.toggleMaximize();
                } else {
                    appWindow.startDragging();
                }
            }
        });

        document.addEventListener("keypress", (e) => {
            if (e.key === "Escape") hideDropdowns();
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
        {#if showServerDropdown || showAccountDropdown || showApplicationDropdown}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div id="overlay" onclick={hideDropdowns}></div>
        {/if}

        <div>
            <button class="select nostyle" onclick={toggleServerDropdown}>
                <span><Server/></span>
                <span>localhost:8080</span>
                <span class="rotate">▲</span>
            </button>
            {#if showServerDropdown}
                <div id="server-dropdown">
                    <button class="nostyle">Add Server +</button>
                    <hr/>
                    <p>Servers</p>
                    <button class="nostyle">localhost:8080</button>
                </div>
            {/if}
        </div>
        <div>
            <button class="select nostyle" onclick={toggleAccountDropdown}>
                <span><Account/></span>
                <span>root</span>
                <span class="rotate">▲</span>
            </button>
            {#if showAccountDropdown}
                <div id="account-dropdown">
                    <button class="nostyle">Add Account +</button>
                    <hr/>
                    <p>Accounts</p>
                    <button class="nostyle">root</button>
                </div>
            {/if}
        </div>
        <div>
            <button class="select nostyle" onclick={toggleApplicationDropdown}>
                <span><ApplicationIcon/></span>
                <span>{project.config?.domain}</span>
                <!-- !! only include if logged into an API account -->
                <span class="rotate">▲</span>
            </button>
            {#if showApplicationDropdown}
                <div id="project-dropdown">
                    <!-- !! only include if logged into an API account -->
                    <button class="nostyle">Add Application +</button>
                    <hr/>
                    <p>Applications</p>
                    <button class="nostyle">ordinary.so</button>
                </div>
            {/if}
        </div>
    </div>
    <div class="center"></div>
    <div class="right">
        <button
                aria-label="Preview"
                class="outline"
                id="preview"
                title="Preview"
        >
            <Preview/>
        </button>
        <button aria-label="Git" class="outline" id="git" title="Git">
            <Git/>
        </button>
        <!-- 
            ?? set to disabled when localhost is selected, or the account does
            ?? not have mutative permissions.
        -->
        <button
                aria-label="Publish"
                disabled={true}
                id="publish"
                onclick={handlePublish}
                title="Publish"
        >
            Publish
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

    #server-dropdown {
        width: 300px;
        background-color: white;
        border-radius: 8px;
        height: 200px;
        position: absolute;
        top: 41px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        padding: 10px 4px;
    }

    #account-dropdown {
        width: 300px;
        background-color: white;
        border-radius: 8px;
        height: 200px;
        position: absolute;
        top: 41px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        padding: 10px 4px;
    }

    #project-dropdown {
        width: 300px;
        background-color: white;
        border-radius: 8px;
        height: 200px;
        position: absolute;
        top: 41px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        padding: 10px 4px;
    }

    #overlay {
        background-color: black;
        opacity: 0.4;
        position: fixed;
        width: 100vw;
        height: 100vh;
        top: 0;
        left: 0;
    }

    p {
        font-size: 11px;
        font-weight: bold;
        color: grey;
        padding-left: 12px;
    }

    hr {
        height: 1px;
        color: lightgrey;
        background-color: lightgrey;
        border: none;
    }

    .rotate {
        rotate: 180deg;
        font-size: 10px !important;
    }

    .select {
        cursor: pointer;
        display: flex;
        align-items: center;
        padding: 2px 6px;
        border-radius: 5px;
    }

    .select > span {
        font-size: 11px;
        margin-right: 5px;
        line-height: 0;
    }

    .center,
    .right {
        width: 33%;
        display: flex;
    }

    .center {
        justify-content: center;
        font-weight: 600;
        font-size: 14px;
    }

    .right {
        justify-content: flex-end;
    }

    .right > button {
        padding: 8px 4px;
    }

    #git,
    #preview {
        border: none;
    }

    button {
        display: flex;
        align-items: center;
    }

    #publish {
        font-weight: 600;
        padding: 6px 10px;
        margin-left: 5px;
        font-size: 10px;
        background-color: black;
        border-color: black;
    }
</style>
