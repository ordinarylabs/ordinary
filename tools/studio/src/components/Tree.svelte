<script lang="ts">
    import { getContext } from "svelte";
    import type { ParentView, Project } from "../types";

    const {
        project: { config, path: projPath },
    }: { project: Project } = getContext("project");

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
                .replace(projPath + "/", "")
                .replace(config?.assets?.dir_path + "/", "");
        });
    });
</script>

<section id="left">
    <div id="left-header">
        <h4>{config?.domain}</h4>
    </div>
    <details>
        <summary>
            Assets<button>+</button>
        </summary>
        {#if config?.assets}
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
            {#each config?.content?.definitions ?? [] as definition}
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
            Templates<button>+</button>
        </summary>
        <ul>
            {#each config?.templates ?? [] as template}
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
            {#each config?.actions ?? [] as action}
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
            {#each config?.models ?? [] as model}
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
        <summary>System</summary>
        <ul>
            <li
                class:selected={view?.view?.[0] == "system" &&
                    view?.view?.[1] == "graph"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["system", "graph"])}
                >
                    graph
                </button>
            </li>
            <li
                class:selected={view?.view?.[0] == "system" &&
                    view?.view?.[1] == "form"}
            >
                <button
                    class="nostyle"
                    onclick={() => setView(["system", "form"])}
                >
                    form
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
