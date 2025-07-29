<script lang="ts">
    import { getContext } from "svelte";
    import type { ModelConfig, Project } from "../types";
    import Edit from "../components/icons/Edit.svelte";

    let view: { view: { model: string | null } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let model: { config: ModelConfig | null } = $derived.by(() => {
        let mc: ModelConfig | null = null;

        project.project.config?.models?.forEach((config) => {
            if (config.name == view.view.model) {
                mc = config;
            }
        });

        return { config: mc };
    });
</script>

<section class="center">
    <span>
        <h1>{model.config?.name}</h1>

        <!-- todo: drop a table that has records listed in uuid sort order -->
        <!-- ?? going to require "admin side" style queries -->
    </span>
</section>

<section class="right">
    <div class="right-header">
        <h5>Fields</h5>
        <button><Edit /></button>
    </div>
    <section>
        {#each model?.config?.fields ?? [] as field}
            <div class="field">
                <strong>{field.name}</strong>
                {#if typeof field.kind == "string"}
                    {field.kind}
                {:else if field.kind.Timestamp}
                    Timestamp
                {:else if field.kind.Enum}
                    {field.kind.Enum.name} Enum
                {:else if field.kind.Object}
                    Object
                {:else if field.kind.List}
                    {field.kind.List.kind} List
                {:else if field.kind.Ref}
                    (Ref) {field.kind.Ref.model +
                        (field.kind.Ref.many ? "[]" : "")}
                {/if}
            </div>
        {/each}
    </section>
</section>

<style>
    .center {
        width: calc(100vw - 450px);
        height: calc(100vh - 66px);
    }

    .center > span {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 12px;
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

    h5 {
        margin-left: 8px;
    }

    .field {
        display: flex;
        justify-content: space-between;
        font-size: 12px;
        padding: 12px;
    }
</style>
