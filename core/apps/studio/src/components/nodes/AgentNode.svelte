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
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ label: string }>> = $props();
</script>

<Wrapper
        title="Agent"
        primaryColor="grey"
        secondaryColor="white"
        name={data.label}
>
    <div class="node">
        <Handle type="target" position={Position.Left}/>
        <Handle type="source" position={Position.Right}/>
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
