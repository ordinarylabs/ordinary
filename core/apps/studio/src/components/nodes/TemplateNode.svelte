<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type {TemplateConfig} from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ config: TemplateConfig }>> = $props();
</script>

<Wrapper
        title="Template"
        primaryColor="green"
        secondaryColor="white"
        name={data.config.name}
>
    <div class="node">
        <Handle type="target" position={Position.Left}/>
        {#if data.config.content?.length || data.config.models?.length || data.config.actions?.length}
            <Handle type="source" position={Position.Right}/>
        {/if}
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
