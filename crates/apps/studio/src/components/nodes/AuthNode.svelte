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

<Wrapper
    title="Identity"
    primaryColor="blue"
    secondaryColor="white"
    name={data.action}
>
    <div class="node">
        <Handle type="target" position={Position.Left} />
        {#if data.action == "register"}
            <Handle type="source" position={Position.Right} />
        {/if}
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
