<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {onMount} from "svelte";
    import type {ContentDefinition, ContentObject, Field} from "../../types";
    import FieldInput from "../FieldInput.svelte";
    import Wrapper from "./Wrapper.svelte";

    let {
        editContentIdx = $bindable(),
        def,
        objects,
    }: {
        editContentIdx: { idx: number | null };
        def: ContentDefinition;
        objects: ContentObject[];
    } = $props();

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let fields: [Field, any][] = $state([]);

    onMount(() => {
        const object = objects[editContentIdx.idx ?? 0];

        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const fieldsMap: Record<string, any> = {};

        object.fields.forEach((field) => {
            fieldsMap[field.name] = field.value;
        });

        def.fields.forEach((field) => {
            const value = fieldsMap[field.name];
            fields.push([field, value]);
        });
    });

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        editContentIdx.idx = null;
    }

    const formId = "edit-content-obj";

    let isLoading = $state({loading: false});
</script>

<Wrapper
        bind:isLoading
        onclose={() => (editContentIdx.idx = null)}
        title={`Edit ${def.name} ${(editContentIdx.idx ?? 0) + 1}`}
>
    <form id={formId} onsubmit={handleSubmit}>
        {#each fields as [field], i (field.idx)}
            <FieldInput {field} {formId} bind:value={fields[i][1]}/>
        {/each}

        <input type="submit" value="Submit"/>
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }
</style>
