<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {IntegrationConfig} from "../types";
    import Edit from "../components/icons/Edit.svelte";
    import IntegrationsTree from "../components/trees/Integrations.svelte";
    import {getProjectContext} from "../project";

    let view: { view: { integration: string | null } } = getContext("view");
    let ctx = getProjectContext();
    let project = $derived(ctx.project);

    let integration: { config: IntegrationConfig | null } = $derived.by(() => {
        let ic: IntegrationConfig | null = null;

        project?.config.integrations?.forEach((config) => {
            if (config.name == view.view.integration) {
                ic = config;
            }
        });

        return {config: ic};
    });
</script>

<!-- todo: need a form displayed with the "Send" on the left and then display the response -->
<!-- todo: on the right. should feel kinda like an API testing client. -->

<IntegrationsTree/>

<section class="center">
    <span>
        <h1>{integration.config?.name}</h1>
    </span>
</section>

<section class="right">
    <div class="right-header">
        <h5>Configuration</h5>
        <button>
            <Edit/>
        </button>
    </div>
    <section>
        <div class="field">
            <strong>Protocol</strong>
            {#if integration.config?.protocol.Json}
                JSON
            {:else if integration.config?.protocol.Grpc}
                gRPC
            {/if}
        </div>
        <div class="field">
            <strong>Endpoint</strong>
            {integration.config?.endpoint}
        </div>
        <div class="field">
            <strong>Send</strong>
            {#if typeof integration.config?.send == "string"}
                {integration.config?.send}
            {:else if integration.config?.send.Timestamp}
                Timestamp
            {:else if integration.config?.send.Enum}
                {integration.config?.send.Enum.name} Enum
            {:else if integration.config?.send.Object}
                Object
            {:else if integration.config?.send.List}
                {integration.config?.send.List.kind} List
            {:else if integration.config?.send.Ref}
                (Ref) {integration.config?.send.Ref.model +
            (integration.config?.send.Ref.many ? "[]" : "")}
            {/if}
        </div>
        <div class="field">
            <strong>Receive</strong>
            {#if typeof integration.config?.send == "string"}
                {integration.config?.send}
            {:else if integration.config?.send.Timestamp}
                Timestamp
            {:else if integration.config?.send.Enum}
                {integration.config?.send.Enum.name} Enum
            {:else if integration.config?.send.Object}
                Object
            {:else if integration.config?.send.List}
                {integration.config?.send.List.kind} List
            {:else if integration.config?.send.Ref}
                (Ref) {integration.config?.send.Ref.model +
            (integration.config?.send.Ref.many ? "[]" : "")}
            {/if}
        </div>
    </section>
</section>

<style>
    .center {
        width: calc(100vw - 522px);
        height: calc(100vh - 41px);
    }

    .center > span {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 12px;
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
