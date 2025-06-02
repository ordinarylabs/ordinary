<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { ActionConfig } from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let { data }: NodeProps<Node<{ config: ActionConfig }>> = $props();
</script>

<Wrapper title="Model" bgColor="indigo" color="white" name={data.config.name}>
    <div class="node">
        <Handle
            style="top:80px"
            id="Query"
            type="target"
            position={Position.Left}
        >
            <div class="left-handle-label">Query</div>
        </Handle>
        <Handle
            style="top:100px"
            id="Insert"
            type="target"
            position={Position.Left}
        >
            <div class="left-handle-label">Insert</div>
        </Handle>

        <Handle type="source" position={Position.Right}></Handle>
    </div>
</Wrapper>

<style>
    .left-handle-label {
        position: relative;
        left: 14px;
        bottom: 5px;
    }

    .node {
        padding: 30px;
    }
</style>
