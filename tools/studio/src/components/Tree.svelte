<script lang="ts">
    import { getContext } from "svelte";
    import type { ParentView, Project } from "../types";
    import NewTemplate from "./modals/NewTemplate.svelte";

    const project: { project: Project } = getContext("project");

    const {
        view,
        setView,
    }: {
        view: { view: [ParentView, string] | null };
        setView(params: [ParentView, string]): void;
    } = getContext("view");

    const { paths: assetPaths }: { paths: string[] } = getContext("assetPaths");

    let displayPaths = $derived.by(() => {
        return assetPaths.map((asset) => {
            return asset
                .replace(project.project.path + "/", "")
                .replace(project.project.config?.assets?.dir_path + "/", "");
        });
    });

    let showNewTemplateModal = $state({ show: false });

    function newTemplate() {
        showNewTemplateModal.show = true;
    }
</script>

{#if showNewTemplateModal.show}
    <NewTemplate bind:showNewTemplateModal />
{/if}

<section id="left">
    <div id="left-header">
        <h4>{project.project.config?.domain}</h4>
    </div>
    <details>
        <summary>
            Assets<button>+</button>
        </summary>
        {#if project.project.config?.assets}
            <ul>
                {#each displayPaths ?? [] as asset}
                    <li
                        class:selected={view?.view?.[0] == "assets" &&
                            view?.view?.[1] == asset}
                    >
                        <button
                            class="nostyle"
                            onclick={() => setView(["assets", asset])}
                        >
                            {asset}
                        </button>
                    </li>
                {/each}
            </ul>
        {/if}
    </details>
    <details>
        <summary>
            Content<button>+</button>
        </summary>
        <ul>
            {#each project.project.config?.content?.definitions ?? [] as definition}
                <li
                    class:selected={view?.view?.[0] == "content" &&
                        view?.view?.[1] == definition.name}
                >
                    <button
                        class="nostyle"
                        onclick={() => setView(["content", definition.name])}
                    >
                        {definition.name}
                    </button>
                </li>
            {/each}
        </ul>
    </details>
    <details>
        <summary>
            Themes<button>+</button>
        </summary>
        <ul></ul>
    </details>
    <details>
        <summary>
            Templates<button onclick={() => newTemplate()}>+</button>
        </summary>
        <ul>
            {#each project.project.config?.templates ?? [] as template}
                <li
                    class:selected={view?.view?.[0] == "templates" &&
                        view?.view?.[1] == template.name}
                >
                    <button
                        class="nostyle"
                        onclick={() => setView(["templates", template.name])}
                    >
                        {template.name}
                    </button>
                </li>
            {/each}
        </ul>
    </details>
    <details>
        <summary>Identity</summary>
        <ul>
            <li
                class:selected={view?.view?.[0] == "identity" &&
                    view?.view?.[1] == "password"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["identity", "password"])}
                >
                    password
                </button>
            </li>
            <li
                class:selected={view?.view?.[0] == "identity" &&
                    view?.view?.[1] == "MFA"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["identity", "MFA"])}
                >
                    MFA
                </button>
            </li>
            <li
                class:selected={view?.view?.[0] == "identity" &&
                    view?.view?.[1] == "tokens"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["identity", "tokens"])}
                >
                    tokens
                </button>
            </li>
        </ul>
    </details>
    <details>
        <summary>
            Actions<button>+</button>
        </summary>
        <ul>
            {#each project.project.config?.actions ?? [] as action}
                <li
                    class:selected={view?.view?.[0] == "actions" &&
                        view?.view?.[1] == action.name}
                >
                    <button
                        class="nostyle"
                        onclick={() => setView(["actions", action.name])}
                    >
                        {action.name}
                    </button>
                </li>
            {/each}
        </ul>
    </details>
    <details>
        <summary>
            Models<button>+</button>
        </summary>
        <ul>
            {#each project.project.config?.models ?? [] as model}
                <li
                    class:selected={view?.view?.[0] == "models" &&
                        view?.view?.[1] == model.name}
                >
                    <button
                        class="nostyle"
                        onclick={() => setView(["models", model.name])}
                    >
                        {model.name}
                    </button>
                </li>
            {/each}
        </ul>
    </details>
    <details>
        <summary>
            Integrations<button>+</button>
        </summary>
        <ul id="integrations-list"></ul>
    </details>
    <details>
        <summary>Explorer</summary>
        <ul>
            <li
                class:selected={view?.view?.[0] == "explorer" &&
                    view?.view?.[1] == "graph"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["explorer", "graph"])}
                >
                    graph
                </button>
            </li>
        </ul>
    </details>
</section>

<style>
    #left {
        width: 225px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: scroll;
    }

    #left-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px;
    }
</style>
