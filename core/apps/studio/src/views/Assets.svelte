<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import {getProjectContext} from "../project";
    import {getFileAsB64} from "../bridge";
    import Edit from "../components/icons/Edit.svelte";
    import AssetsTree from "../components/trees/Assets.svelte";

    let view: { view: { asset: string | null } } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);

    let src = $derived.by(async () => {
        if (project && project.config.assets?.dir_path && view.view.asset) {
            const b64 = await getFileAsB64(
                project.path,
                project.config.assets?.dir_path + "/" + view.view.asset,
            );

            const ext = view.view.asset.split(".").at(-1);

            switch (ext) {
                case "gif":
                    return `data:image/gif;base64, ${b64}`;
                case "svg":
                    return `data:image/svg+xml;base64, ${b64}`;
                case "jpg":
                case "jpeg":
                    return `data:image/jpeg;base64, ${b64}`;
                case "png":
                    return `data:image/png;base64, ${b64}`;
                case "apng":
                    return `data:image/apng;base64, ${b64}`;
                case "webp":
                    return `data:image/webp;base64, ${b64}`;
                case "avif":
                    return `data:image/avif;base64, ${b64}`;
                case "tif":
                case "tiff":
                    return `data:image/tiff;base64, ${b64}`;
                case "bmp":
                    return `data:image/bmp;base64, ${b64}`;
                case "ico":
                    return `data:image/vnd.microsoft.icon;base64, ${b64}`;
                default:
                    return null;
            }
        } else {
            return null;
        }
    });
</script>

<AssetsTree/>

<section id="assets-center" class="center">
    <section id="asset-preview">
        {#await src then src}
            {#if src !== null}
                <img {src} alt="preview"/>
            {/if}
        {/await}
    </section>
</section>

<section class="right">
    <div class="right-header">
        <h5>Metadata</h5>
        <button>
            <Edit/>
        </button>
    </div>
</section>

<style>
    .center {
        width: calc(100vw - 450px);
        height: calc(100vh - 41px);
    }

    #asset-preview {
        display: flex;
        align-items: center;
        justify-content: center;
        height: 100%;
    }

    img {
        max-width: 100%;
        max-height: 100%;
    }

    .right {
        width: 225px;
        height: calc(100vh - 41px);
        overflow-y: auto;
        border-left: 1px solid lightgrey;
    }

    .right-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px;
    }
</style>
