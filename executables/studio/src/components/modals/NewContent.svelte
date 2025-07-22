<script lang="ts">
    import { onMount } from "svelte";
    import type { ContentDefinition, Field } from "../../types";
    import FieldInput from "../FieldInput.svelte";
    import Wrapper from "./Wrapper.svelte";

    let {
        showNewContentModal = $bindable(),
        def,
    }: {
        showNewContentModal: { show: boolean };
        def: ContentDefinition;
    } = $props();

    let fields: [Field, any][] = $state([]);

    onMount(() => {
        def.fields.forEach((field) => {
            fields.push([field, null]);
        });
    });

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();

        showNewContentModal.show = false;
    }

    const formId = "new-content";

    let isLoading = $state({ loading: false });
</script>

<Wrapper
    bind:isLoading
    title={`New ${def.name}`}
    onclose={() => (showNewContentModal.show = false)}
>
    <form id={formId} onsubmit={handleSubmit}>
        {#each fields as [field], i}
            <FieldInput {field} {formId} bind:value={fields[i][1]} />
        {/each}

        <input type="submit" value="Create" />
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }
</style>
