<script lang="ts">
    import { getContext } from "svelte";
    import type { StaticChildren, Project } from "../../types";

    const view: {
        view: { static: StaticChildren; content: string };
        setStaticChild(params: StaticChildren): void;
        setContent(content: string): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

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
            onclick={() => view.setStaticChild("assets")}
            class={view.view.static == "assets" ? undefined : "nostyle"}
        >
            Assets
        </button>
        <button
            onclick={() => view.setStaticChild("flags")}
            class={view.view.static == "flags" ? undefined : "nostyle"}
        >
            Flags
        </button>
    </nav>
    {#if view.view.static == "content"}
        <ul>
            <li><button class="outline">+ New</button></li>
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
    {/if}
</section>

<style>
    #left {
        width: 225px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: scroll;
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

    li.selected {
        background-color: lightgrey;
        width: unset;
        border-radius: 5px;
    }
</style>
