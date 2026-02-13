<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import Upload from "../icons/Upload.svelte";

    let view: {
        view: {
            content: string | null;
            asset: string | null;
        };
        setContent(content: string): void;
        setAsset(asset: string): void;
    } = getContext("view");

    let assetPaths: { paths: string[] } = getContext("assetPaths");

    let filteredPaths = $derived.by(() => {
        return assetPaths.paths.filter((path) => {
            const ext = path.split(".").at(-1);

            switch (ext) {
                // todo: support more media types
                case "gif":
                case "svg":
                case "jpg":
                case "jpeg":
                case "png":
                case "webp": {
                    return true;
                }
            }
        });
    });
</script>

<section id="left">
    <ul>
        <li class="asset-header">
            <strong>Assets</strong>
            <button
                    aria-label="Upload Asset"
                    class="nostyle add"
                    title="Upload Asset"
            >
                <Upload/>
            </button>
        </li>
        {#each filteredPaths as path (path)}
            <li class={path === view.view.asset ? "selected" : undefined}>
                <button onclick={() => view.setAsset(path)} class="nostyle">
                    {path}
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
