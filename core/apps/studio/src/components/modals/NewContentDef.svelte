<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {Project} from "../../types";
    import Wrapper from "./Wrapper.svelte";
    import {newContentDef} from "../../bridge";
    import {setNewProject} from "../../utils/setNewProject";

    let project = getContext("project") as {
        project: Project;
        setProject(params: Project): void;
    };

    let {
        showNewContentDefModal = $bindable(),
    }: {
        showNewContentDefModal: { show: boolean };
    } = $props();

    let isLoading = $state({loading: false});

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        isLoading.loading = true;

        const formData = new FormData(e.currentTarget as HTMLFormElement);

        const name = formData.get("name");

        if (project.project.path && typeof name == "string") {
            const port = await newContentDef(project.project.path, name);

            const updatedProject = await setNewProject(
                project.project.path,
                port,
            );
            project.setProject(updatedProject);
        }

        isLoading.loading = false;
        showNewContentDefModal.show = false;
    }

    const formId = "new-content-def";
</script>

<Wrapper
        bind:isLoading
        title="New Definition"
        onclose={() => (showNewContentDefModal.show = false)}
>
    <form id={formId} onsubmit={handleSubmit}>
        <label>
            Name
            <input id="name" name="name" type="text"/>
        </label>

        <input type="submit" value="Create"/>
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }
</style>
