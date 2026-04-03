<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext, onMount} from "svelte";
    import type {ContentDefinition, ContentObject, Field} from "../../types";
    import {getProjectContext, type Project} from "../../project"
    import FieldInput from "../FieldInput.svelte";
    import Wrapper from "./Wrapper.svelte";
    import {setNewProject} from "../../utils/setNewProject";

    let {
        editContentUuid = $bindable(),
        def,
        objects,
    }: {
        editContentUuid: { uuid: string | null };
        def: ContentDefinition;
        objects: ContentObject[];
    } = $props();

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let fields: [Field, any][] = $state([]);

    onMount(() => {
        const object = objects.find((obj) => obj.uuid === editContentUuid.uuid);

        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const fieldsMap: Record<string, any> = {};

        object?.fields.forEach((field) => {
            fieldsMap[field.name] = field.value;
        });

        def.fields.forEach((field) => {
            const value = fieldsMap[field.name];
            fields.push([field, value]);
        });
    });

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        isLoading.loading = true;

        if (project && project.path && editContentUuid.uuid) {
            console.log(fields);
            const contentObject: ContentObject = {
                uuid: editContentUuid.uuid,
                instance_of: def.name,
                // todo: do better form validation
                fields: fields.map(([field, value]) => {
                    return {
                        name: field.name,
                        value: value,
                    };
                }),
            };

            await project.editContentObj(contentObject);

            const updatedProject = await setNewProject(
                project.path,
                project.port,
            );
            setProject(updatedProject);
        }

        isLoading.loading = false;
        editContentUuid.uuid = null;
    }

    const formId = "edit-content-obj";

    let isLoading = $state({loading: false});
</script>

<Wrapper
        bind:isLoading
        onclose={() => (editContentUuid.uuid = null)}
        title={`Edit ${def.name}`}
>
    <strong class="uuid">({editContentUuid.uuid})</strong>
    <form id={formId} onsubmit={handleSubmit}>
        {#each fields as [field], i (field.idx)}
            <FieldInput {field} {formId} bind:value={fields[i][1]}/>
        {/each}

        <input type="submit" value="Submit"/>
    </form>
</Wrapper>

<style>
    form {
        margin-top: 20px;
    }

    input[type="submit"] {
        margin-top: 10px;
    }

    .uuid {
        color: darkgrey;
    }
</style>
