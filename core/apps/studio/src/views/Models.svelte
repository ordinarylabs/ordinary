<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {ModelConfig} from "../types";
    import Edit from "../components/icons/Edit.svelte";
    import {itemsList} from "../bridge";
    import ModelsTree from "../components/trees/Models.svelte";
    import {getProjectContext} from "../project";

    let view: { view: { model: string | null } } = getContext("view");
    let ctx = getProjectContext();
    let project = $derived(ctx.project);

    let model: { config: ModelConfig | null } = $derived.by(() => {
        let mc: ModelConfig | null = null;

        project?.config.models?.forEach((config) => {
            if (config.name == view.view.model) {
                mc = config;
            }
        });

        return {config: mc};
    });

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let items = $state([] as any[]);

    $effect(() => {
        items = [];

        if (project && project.path && model.config) {
            itemsList(project.path, model.config.name).then(
                (newItems) => {
                    items = newItems;
                },
            );
        }
    });
</script>

<ModelsTree/>

<section class="center">
    <div>
        <h1>{model.config?.name}</h1>

        <table>
            <tbody>
            <tr>
                {#each model?.config?.fields ?? [] as field, i (i)}
                    <th>{field.name}</th>
                {/each}
            </tr>
            {#each items as item, i (i)}
                <tr>
                    {#each item as field, i (i)}
                        <td>{field}</td>
                    {/each}
                </tr>
            {/each}
            </tbody>
        </table>
    </div>
</section>

<section class="right">
    <div class="right-header">
        <h5>Fields</h5>
        <button>
            <Edit/>
        </button>
    </div>
    <section>
        {#each model?.config?.fields ?? [] as field, i (i)}
            <div class="field">
                <strong>{field.name}</strong>
                {#if typeof field.kind == "string"}
                    {field.kind}
                {:else if field.kind.Timestamp}
                    Timestamp
                {:else if field.kind.Enum}
                    {field.kind.Enum.name}:
                    {#each field.kind.Enum.opts as opt, i (opt.idx)}
                        {i === 0 ? "" : " | "}{opt.name}
                    {/each}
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
        width: calc(100vw - 522px);
        height: calc(100vh - 41px);
    }

    .center > div {
        padding: 12px;
    }

    table {
        border-spacing: 0;
        border: 1px solid lightgrey;
        width: 100%;
    }

    td,
    th {
        padding: 4px;
        border: 1px solid lightgrey;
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
