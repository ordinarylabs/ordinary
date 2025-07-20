<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { IntegrationConfig } from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let { data }: NodeProps<Node<{ config: IntegrationConfig }>> = $props();
</script>

<Wrapper
    title="Integration"
    bgColor="orange"
    color="white"
    name={data.config.name}
>
    <div class="node">
        <Handle type="target" position={Position.Left} />
        <Handle type="source" position={Position.Right} />
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
