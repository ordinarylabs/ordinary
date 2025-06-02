<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { ActionConfig } from "../../types";

    let { data }: NodeProps<Node<{ config: ActionConfig }>> = $props();
</script>

<div class="node">
    <strong>{data.config.name}</strong>
    <Handle type="target" position={Position.Left} />
    <Handle type="source" position={Position.Right} />
</div>

<style>
    .node {
        padding: 20px;
        background-color: indigo;
        color: white;
    }
</style>
