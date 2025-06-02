<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { AuthConfig } from "../../types";

    let { data }: NodeProps<Node<{ config: AuthConfig; action: string }>> =
        $props();
</script>

<div class="node">
    <strong>{data.action}</strong>
    <Handle type="target" position={Position.Left} />
    <Handle type="source" position={Position.Right} />
</div>

<style>
    .node {
        padding: 20px;
        background-color: blue;
        color: white;
    }
</style>
