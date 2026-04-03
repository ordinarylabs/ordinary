<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import {getProjectContext} from "../../project";
    import NewContentDef from "../modals/NewContentDef.svelte";

    let view: {
        view: {
            content: string | null;
            asset: string | null;
        };
        setContent(content: string): void;
        setAsset(asset: string): void;
    } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);

    let showNewContentDefModal = $state({show: false});

    function addContentDef() {
        showNewContentDefModal.show = true;
    }
</script>

{#if showNewContentDefModal.show}
    <NewContentDef bind:showNewContentDefModal></NewContentDef>
{/if}

<section id="left">
    <ul>
        <li class="content-header">
            <strong>Content</strong>
            <button
                    aria-label="Add Content"
                    class="nostyle add"
                    onclick={addContentDef}
                    title="Add Content"
            >
                +
            </button>
        </li>
        {#each project?.config.content?.definitions ?? [] as content (content.idx)}
            <li
                    class={content.name === view.view.content
                    ? "selected"
                    : undefined}
            >
                <button
                        onclick={() => view.setContent(content.name)}
                        class="nostyle"
                >
                    {content.name}
                </button>
            </li>
        {/each}
    </ul>
</section>

<style>
    #left {
        width: 225px;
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

    li.content-header,
    li.asset-header {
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
</style>
