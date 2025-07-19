<script lang="ts">
    import { getContext } from "svelte";
    import type { ParentView, Project } from "../types";
    import { getFileAsB64 } from "../bridge";
    import Edit from "../components/icons/Edit.svelte";

    let view: { view: { asset: string | null } } = getContext("view");
    let {
        project: { path: projPath, config },
    }: { project: Project } = getContext("project");

    let src = $derived.by(async () => {
        console.log(view.view.asset);
        const b64 = await getFileAsB64(
            projPath ?? "",
            config?.assets?.dir_path + "/" + view.view.asset,
        );

        return `data:image/png;base64, ${b64}`;
    });
</script>

<section id="assets-center" class="center">
    <section id="asset-preview">
        {#await src then src}
            <img {src} alt="preview" />
        {/await}
    </section>
</section>

<section class="right">
    <div class="right-header">
        <h5>Metadata</h5>
        <button><Edit /></button>
    </div>
</section>

<style>
    .center {
        width: calc(100vw - 450px);
        height: calc(100vh - 66px);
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
        height: calc(100vh - 66px);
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
