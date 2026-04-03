<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext, onMount} from "svelte";
    import type {ContentDefinition, ContentObject, Field} from "../../types";
    import {getProjectContext, type Project} from "../../project";
    import FieldInput from "../FieldInput.svelte";
    import Wrapper from "./Wrapper.svelte";
    import {setNewProject} from "../../utils/setNewProject";

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    let {
        showNewContentObjModal = $bindable(),
        def,
    }: {
        showNewContentObjModal: { show: boolean };
        def: ContentDefinition;
    } = $props();

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let fields: [Field, any][] = $state([]);
    let isLoading = $state({loading: false});

    onMount(() => {
        def.fields.forEach((field) => {
            fields.push([field, null]);
        });
    });

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        isLoading.loading = true;

        if (project?.path) {
            const contentObject: ContentObject = {
                uuid: window.crypto.randomUUID(),
                instance_of: def.name,
                // todo: do better form validation
                fields: fields.map(([field, value]) => {
                    return {
                        name: field.name,
                        value: value,
                    };
                }),
            };

            await project.newContentObj(contentObject);

            const updatedProject = await setNewProject(
                project.path,
                project.port,
            );
            setProject(updatedProject);
        }

        isLoading.loading = false;
        showNewContentObjModal.show = false;
    }

    const formId = "new-content-obj";
</script>

<Wrapper
        bind:isLoading
        onclose={() => (showNewContentObjModal.show = false)}
        title={`New ${def.name}`}
>
    <form id={formId} onsubmit={handleSubmit}>
        {#each fields as [field], i (field.idx)}
            <FieldInput {field} {formId} bind:value={fields[i][1]}/>
        {/each}

        <input type="submit" value="Create"/>
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }
</style>
