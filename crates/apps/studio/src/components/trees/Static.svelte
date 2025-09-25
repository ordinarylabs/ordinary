<script lang="ts">
    import { getContext } from "svelte";
    import type { StaticChildren, Project } from "../../types";
    import Upload from "../icons/Upload.svelte";
    import NewContentDef from "../modals/NewContentDef.svelte";

    let view: {
        view: {
            static: StaticChildren;
            content: string | null;
            asset: string | null;
        };
        setStaticChild(params: StaticChildren): void;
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

    let project: { project: Project } = getContext("project");

    let showNewContentDefModal = $state({ show: false });

    function addContentDef() {
        showNewContentDefModal.show = true;
    }
</script>

{#if showNewContentDefModal.show}
    <NewContentDef bind:showNewContentDefModal></NewContentDef>
{/if}

<section id="left">
    <h4>Static</h4>
    <nav>
        <button
            onclick={() => view.setStaticChild("content")}
            class={view.view.static == "content" ? undefined : "nostyle"}
        >
            Content
        </button>
        <button
            onclick={() => view.setStaticChild("flags")}
            class={view.view.static == "flags" ? undefined : "nostyle"}
        >
            Flags
        </button>
        <button
            onclick={() => view.setStaticChild("assets")}
            class={view.view.static == "assets" ? undefined : "nostyle"}
        >
            Assets
        </button>
    </nav>
    {#if view.view.static == "content"}
        <ul>
            <li class="content-header">
                <strong>Definitions</strong>
                <button
                    aria-label="Add Definition"
                    title="Add Definition"
                    class="nostyle add"
                    onclick={addContentDef}
                >
                    +
                </button>
            </li>
            {#each project.project.config?.content?.definitions ?? [] as content}
                <li
                    class={content.name == view.view.content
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
    {:else if view.view.static == "assets"}
        <ul>
            <li class="asset-header">
                <strong>Assets</strong>
                <button
                    aria-label="Upload Asset"
                    title="Upload Asset"
                    class="nostyle add"
                >
                    <Upload />
                </button>
            </li>
            {#each filteredPaths as path}
                <li class={path == view.view.asset ? "selected" : undefined}>
                    <button onclick={() => view.setAsset(path)} class="nostyle">
                        {path}
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    #left {
        width: 225px;
        height: calc(100vh - 66px);
        border-right: 1px solid lightgrey;
        overflow-y: auto;
    }
    nav {
        display: flex;
        padding: 8px 4px;
        border-bottom: 1px solid lightgrey;
        border-top: 1px solid lightgrey;
        justify-content: space-between;
    }

    h4 {
        margin-left: 12px;
    }

    nav > button {
        font-size: 11px;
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
