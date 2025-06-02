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
    <strong class="title">Model</strong>
    <p class="name">{data.config.name}</p>
    <Handle style="top:80px" id="Insert" type="target" position={Position.Left}>
        <div class="left-handle-label">Insert</div>
    </Handle>
    <div class="right-handle-label">Query</div>
    <Handle id="Query" type="source" position={Position.Right}></Handle>
</div>

<style>
    .title {
        position: relative;
        right: 60px;
        bottom: 8px;
    }

    .name {
        position: relative;
        bottom: 20px;
        right: 60px;
    }

    .left-handle-label {
        position: relative;
        left: 14px;
        bottom: 5px;
    }

    .right-handle-label {
        position: relative;
        left: 82px;
        bottom: 34px;
    }

    .node {
        padding: 20px 70px;
        background-color: indigo;
        color: white;
    }
</style>
