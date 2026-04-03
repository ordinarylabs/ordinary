<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {open} from "@tauri-apps/plugin-dialog";
    import {getContext, onMount} from "svelte";
    import type {AccountMeta} from "../types";
    import {getProjectContext, type Project} from "../project";
    import {deploy, download, listAccounts, publish} from "../bridge";
    import NewProject from "./modals/NewProject.svelte";
    import {setNewProject} from "../utils/setNewProject";
    import {getCurrentWindow} from "@tauri-apps/api/window";
    import Server from "./icons/Server.svelte";
    import Account from "./icons/Account.svelte";
    import ApplicationIcon from "./icons/Application.svelte";
    import AddAccount from "./modals/AddAccount.svelte";
    import Files from "./icons/Files.svelte";
    import {getProjNames} from "../state";

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    let accountsList = $state<AccountMeta[]>([]);
    let projectsList = $state<[string, string][]>([]);

    onMount(async () => {
        accountsList = await listAccounts();
        projectsList = await getProjNames();
    })

    let availableAccounts = $derived.by(() =>
        [...new Set(accountsList.filter((account) => account.project === project?.config.domain).map((account) => account.name))].sort()
    );

    let currentAccount = $derived.by(() =>
        // todo: have this be selectable
        accountsList.find((account) => account.name === availableAccounts[0])
    );

    let showNewProjectModal = $state({show: false});
    let addAccountModalVisibility = $state({show: false});

    async function addApplication() {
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

    async function showAddAccountModal() {
        toggleAccountDropdown();
        addAccountModalVisibility.show = true;
    }

    function newProjectHandle() {
        toggleApplicationDropdown();
        showNewProjectModal.show = true;
    }

    // eslint-disable-next-line @typescript-eslint/no-unused-vars
    async function downloadProject() {
        if (project && project.path && project.port && project.config) {
            const directory = await open({
                multiple: false,
                directory: true,
            });

            if (directory) {
                await download(
                    project.path,
                    project.port,
                    // todo: don't just use forward slash
                    `${directory}/${project.config.domain}/static`,
                );
            }
        }
    }

    async function handlePublish() {
        if (project && project.path && currentAccount) {
            await publish(project.path, currentAccount);
        }
    }

    let showServerDropdown = $state(false);
    let showAccountDropdown = $state(false);
    let showApplicationDropdown = $state(false);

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

    async function selectProject(projectPath: string) {
        const port = await deploy(projectPath);
        const project = await setNewProject(projectPath, port);
        setProject(project);
    }
</script>

{#if showNewProjectModal.show}
    <NewProject bind:showNewProjectModal></NewProject>
{/if}

{#if addAccountModalVisibility.show}
    <AddAccount bind:addAccountModalVisibility></AddAccount>
{/if}

<header bind:this={headerElement}>
    <div class="left">
        {#if showServerDropdown || showAccountDropdown || showApplicationDropdown}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div id="overlay" onclick={hideDropdowns}></div>
        {/if}

        <div>
            <button class="select nostyle" onclick={toggleApplicationDropdown}>
                <span><ApplicationIcon/></span>
                <span>{project?.config.domain}</span>
                <!-- !! only include if logged into an API account -->
                <span class="rotate">▲</span>
            </button>
            {#if showApplicationDropdown}
                <div id="project-dropdown">
                    <button class="nostyle" onclick={newProjectHandle}>+&nbsp;&nbsp;New Project...</button>
                    <button style="margin-top: -8px;" class="nostyle" onclick={addApplication}>
                        <Files/>&nbsp;Open...
                    </button>
                    <hr/>
                    <p>Projects</p>

                    {#each projectsList as [project, path] (project)}
                        <button class="nostyle" onclick={() => selectProject(path)}>{project}</button>
                    {/each}

                </div>
            {/if}
        </div>
        <div>
            <button class="select nostyle" onclick={toggleAccountDropdown}>
                <span><Account/></span>
                <span>{currentAccount?.name}</span>
                <span class="rotate">▲</span>
            </button>
            {#if showAccountDropdown}
                <div id="account-dropdown">
                    <button class="nostyle" onclick={showAddAccountModal}>Add Account +</button>
                    <hr/>
                    <p>Accounts</p>
                    {#each availableAccounts as account (account)}
                        <button class="nostyle">{account}</button>
                    {/each}
                </div>
            {/if}
        </div>
    </div>
    <div class="center">
        <div>
            <div class="select nostyle">
                <span><Server/></span>
                <span>{currentAccount?.domain}</span>
            </div>
        </div>
    </div>
    <div class="right">
        <button
                aria-label="Publish"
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

    .left {
        padding-left: 70px;
        width: calc(33% - 70px);
        display: flex;
        align-items: center;
    }

    #account-dropdown {
        width: 300px;
        background-color: white;
        border-radius: 8px;
        min-height: 200px;
        position: absolute;
        top: 41px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        padding: 10px 4px;
        z-index: 10;
    }

    #project-dropdown {
        width: 300px;
        background-color: white;
        border-radius: 8px;
        min-height: 200px;
        position: absolute;
        top: 41px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        padding: 10px 4px;
        z-index: 10;
    }

    #overlay {
        background-color: black;
        opacity: 0.4;
        position: fixed;
        width: 100vw;
        height: 100vh;
        top: 0;
        left: 0;
        z-index: 9;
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

    button {
        display: flex;
        align-items: center;
    }

    #publish {
        padding: 6px 10px;
        margin: 0 5px;
        font-size: 10px;
        background-color: black;
        border-color: black;
    }
</style>
