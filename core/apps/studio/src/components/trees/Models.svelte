<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import {getProjectContext} from "../../project";

    const view: {
        view: {
            action: string | null;
            model: string | null;
            integration: string | null;
        };
        setModel(model: string): void;
    } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
</script>

<section id="left">
    <ul>
        <li class="models-header">
            <strong>Models</strong>
            <button
                    aria-label="Add Definition"
                    class="nostyle add"
                    title="Add Definition"
            >
                +
            </button>
        </li>
        {#each project?.config.models ?? [] as model, i (i)}
            <li class={model.name === view.view.model ? "selected" : undefined}>
                <button
                        onclick={() => view.setModel(model.name)}
                        class="nostyle"
                >
                    {model.name}
                </button>
            </li>
        {/each}
    </ul>
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: auto;
    }

    ul {
        margin: 10px 4px;
    }

    li {
        padding: 3px 6px;
    }

    li.actions-header,
    li.models-header,
    li.integrations-header {
        margin-bottom: 10px;
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    button.add {
        font-size: 16px;
        padding: 0;
        padding-bottom: 4px;
    }

    li.selected {
        background-color: lightgrey;
        width: unset;
        border-radius: 5px;
    }

    li > button {
        display: flex;
        align-items: center;
        gap: 4px;
    }
</style>
