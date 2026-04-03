<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import {newTemplate} from "../../bridge";
    import Wrapper from "./Wrapper.svelte";
    import {getProjectContext, type Project} from "../../project";
    import {setNewProject} from "../../utils/setNewProject";

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    let {
        showNewTemplateModal = $bindable(),
    }: { showNewTemplateModal: { show: boolean } } = $props();

    let name = $state("");
    let route = $state("");
    let mime = $state(undefined);

    let isLoading = $state({loading: false});

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();

        if (project?.path && name && route && mime) {
            isLoading.loading = true;

            const port = await newTemplate(
                project?.path,
                name,
                route,
                mime,
            );

            const updatedProject = await setNewProject(
                project?.path,
                port,
            );
            setProject(updatedProject);

            isLoading.loading = false;
            showNewTemplateModal.show = false;
        } else {
            // todo: display error message that items need be selected
            console.log(mime, name, route);
        }
    }
</script>

<Wrapper
        bind:isLoading
        title="New Template"
        onclose={() => (showNewTemplateModal.show = false)}
>
    <form onsubmit={handleSubmit}>
        <label>
            Name
            <input bind:value={name} placeholder="my-template" type="text"/>
        </label>

        <label>
            Route
            <input bind:value={route} placeholder="/my-route" type="text"/>
        </label>

        <label>
            MIME
            <select bind:value={mime}>
                <option value="application/json">application/json</option>
                <option value="image/svg+xml">image/svg+xml</option>
                <option value="text/css">text/css</option>
                <option value="text/csv">text/csv</option>
                <option value="text/html" selected>text/html</option>
                <option value="text/javascript">text/javascript</option>
                <option value="text/plain">text/plain</option>
                <option value="text/xml">text/xml</option>
            </select>
        </label>

        <input type="submit" value="Create"/>
    </form>
</Wrapper>
