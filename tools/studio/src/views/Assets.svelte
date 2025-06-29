<script lang="ts">
    import { getContext } from "svelte";
    import type { ParentView, Project } from "../types";
    import { getFileAsB64 } from "../bridge";

    let { view }: { view: { view: [ParentView, string] } } = getContext("view");
    let {
        project: { path: projPath, config },
    }: { project: Project } = getContext("project");

    let src = $derived.by(async () => {
        const b64 = await getFileAsB64(
            projPath ?? "",
            config?.assets?.dir_path + "/" + view.view[1],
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
</style>
