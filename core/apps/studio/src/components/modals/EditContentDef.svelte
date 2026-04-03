<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext, onMount} from "svelte";
    import type {ContentDefinition, Field} from "../../types";
    import {getProjectContext, type Project} from "../../project";
    import Wrapper from "./Wrapper.svelte";
    import FieldPicker from "../FieldPicker.svelte";
    import {setNewProject} from "../../utils/setNewProject";

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    let {
        showEditContentDefModal = $bindable(),
        def,
    }: {
        showEditContentDefModal: { show: boolean };
        def: ContentDefinition,
    } = $props();

    let isLoading = $state({loading: false});

    let fields = $state<Field[]>([]);

    onMount(() => {
        fields = def.fields;
    });

    function addField(e: Event) {
        e.preventDefault();

        fields.push({
            idx: fields.length,
            name: `field_${fields.length}`,
            kind: 'String',
        });
    }

    function removeField(i: number) {
        fields.splice(i, 1);
    }

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        isLoading.loading = true;

        const formData = new FormData(e.currentTarget as HTMLFormElement);

        const name = formData.get("name");

        if (project && project.path && typeof name == "string" && name.length > 0) {
            const port = await project.editContentDef(def.idx, name, fields);

            const updatedProject = await setNewProject(
                project.path,
                port,
            );
            setProject(updatedProject);
        }

        isLoading.loading = false;
        showEditContentDefModal.show = false;
    }

    const formId = "new-content-def";
</script>

<Wrapper
        bind:isLoading
        title="Edit Definition"
        onclose={() => (showEditContentDefModal.show = false)}
>
    <form id={formId} onsubmit={handleSubmit}>
        <label>
            Name
            <input id="name" name="name" type="text" value={def.name}/>
        </label>

        <div class="fields-header"><h3>Fields</h3>
            <button onclick={addField}>Add Field +</button>
        </div>
        {#each fields as field, i (i)}
            <span class="field">
                <FieldPicker bind:name={field.name} bind:kind={field.kind}/>
                <button onclick={() => removeField(i)}>x</button>
            </span>
        {/each}

        <input type="submit" value="Save"/>
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }

    .fields-header {
        display: flex;
        flex-direction: row;
        justify-content: space-between;
        align-items: center;
    }

    .fields-header > button {
        height: fit-content;
    }

    .field {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }
</style>
