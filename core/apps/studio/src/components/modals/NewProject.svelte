<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import {newProject} from "../../bridge";
    import {open} from "@tauri-apps/plugin-dialog";
    import type {Project} from "../../types";
    import {setNewProject} from "../../utils/setNewProject";

    import Wrapper from "./Wrapper.svelte";
    import Files from "../icons/Files.svelte";

    const {setProject} = getContext("project") as {
        setProject(params: Project): void;
    };

    let {
        showNewProjectModal = $bindable(),
    }: { showNewProjectModal: { show: boolean } } = $props();
    let dest: { path: null | string } = $state({path: null});

    let name = $state("");
    let domain = $state("");

    async function handleSelectDest() {
        const directory = await open({
            multiple: false,
            directory: true,
        });

        if (directory) {
            dest.path = directory;
        }
    }

    let isLoading = $state({loading: false});

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();

        if (dest.path == null) {
            // todo: display error message that says user needs to
            // todo: select a destination.
        } else {
            isLoading.loading = true;

            try {
                const projPath = `${dest.path}/${name}`;
                const port = await newProject(projPath, domain);

                const project = await setNewProject(projPath, port);
                setProject(project);

                showNewProjectModal.show = false;
            } catch (err) {
                console.log(err);
            }

            isLoading.loading = false;
            showNewProjectModal.show = false;
        }
    }
</script>

<!-- todo: should have option to pick from a "catalog" of sample projects
     todo: or copy from a git repo. -->

<Wrapper
        bind:isLoading
        title="New Project"
        onclose={() => (showNewProjectModal.show = false)}
>
    <form onsubmit={handleSubmit}>
        <label>
            Domain
            <input
                    placeholder="my.project.com"
                    bind:value={domain}
                    type="text"
            />
        </label>

        <button class="outline" onclick={handleSelectDest}>
            <span id="files-icon"><Files/></span>&nbsp;<span>{#if dest.path}{dest.path}{:else}Location...{/if}</span>
        </button>

        <input type="submit" value="Create"/>
    </form>
</Wrapper>

<style>
    p {
        font-size: 14px;
    }

    button {
        margin-top: -10px;
        margin-bottom: 20px;
        display: flex;
        align-items: center;
    }

    #files-icon {
        margin-top: 3px;
    }
</style>
