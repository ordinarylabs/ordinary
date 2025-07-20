<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { AuthConfig } from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let { data }: NodeProps<Node<{ config: AuthConfig; action: string }>> =
        $props();
</script>

<Wrapper title="Identity" bgColor="blue" color="white" name={data.action}>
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
