<script lang="ts">
    import { getContext } from "svelte";
    import type { InteractionChildren, Project } from "../../types";
    import Rust from "../icons/Rust.svelte";
    import JavaScript from "../icons/JavaScript.svelte";
    import Rest from "../icons/Rest.svelte";
    import Grpc from "../icons/Grpc.svelte";

    const view: {
        view: {
            interaction: InteractionChildren;
            action: string | null;
            model: string | null;
            integration: string | null;
        };
        setInteractionChild(params: InteractionChildren): void;
        setAction(action: string): void;
        setModel(model: string): void;
        setIntegration(integration: string): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

<section id="left">
    <h4>Interaction</h4>
    <nav>
        <button
            onclick={() => view.setInteractionChild("actions")}
            class={view.view.interaction == "actions" ? undefined : "nostyle"}
        >
            Actions
        </button>
        <button
            onclick={() => view.setInteractionChild("models")}
            class={view.view.interaction == "models" ? undefined : "nostyle"}
        >
            Models
        </button>
        <button
            onclick={() => view.setInteractionChild("integrations")}
            class={view.view.interaction == "integrations"
                ? undefined
                : "nostyle"}
        >
            Integrations
        </button>
    </nav>
    {#if view.view.interaction == "actions"}
        <ul>
            <li class="actions-header">
                <strong>Actions</strong>
                <button
                    aria-label="Add Action"
                    title="Add Action"
                    class="nostyle add"
                >
                    +
                </button>
            </li>
            {#each project.project.config?.actions ?? [] as action}
                <li
                    class={action.name == view.view.action
                        ? "selected"
                        : undefined}
                >
                    <button
                        onclick={() => view.setAction(action.name)}
                        class="nostyle"
                    >
                        {#if action.lang == "Rust"}
                            <Rust />
                        {:else if action.lang == "JavaScript"}
                            <JavaScript />
                        {/if}
                        {action.name}
                    </button>
                </li>
            {/each}
        </ul>
    {:else if view.view.interaction == "models"}
        <ul>
            <li class="models-header">
                <strong>Definitions</strong>
                <button
                    aria-label="Add Definition"
                    title="Add Definition"
                    class="nostyle add"
                >
                    +
                </button>
            </li>
            {#each project.project.config?.models ?? [] as model}
                <li
                    class={model.name == view.view.model
                        ? "selected"
                        : undefined}
                >
                    <button
                        onclick={() => view.setModel(model.name)}
                        class="nostyle"
                    >
                        {model.name}
                    </button>
                </li>
            {/each}
        </ul>
    {:else if view.view.interaction == "integrations"}
        <ul>
            <li class="integrations-header">
                <strong>Integrations</strong>
                <button
                    aria-label="Add Integration"
                    title="Add Integration"
                    class="nostyle add"
                >
                    +
                </button>
            </li>
            {#each project.project.config?.integrations ?? [] as integration}
                <li
                    class={integration.name == view.view.integration
                        ? "selected"
                        : undefined}
                >
                    <button
                        onclick={() => view.setIntegration(integration.name)}
                        class="nostyle"
                    >
                        {#if integration.protocol.Rest}
                            <Rest />
                        {:else if integration.protocol.Grpc}
                            <Grpc />
                        {/if}
                        {integration.name}
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    #left {
        width: 250px;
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
