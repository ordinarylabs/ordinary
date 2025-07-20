<script lang="ts">
    import {
        Handle,
        Position,
        type NodeProps,
        type Node,
    } from "@xyflow/svelte";
    import type { TemplateConfig } from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let { data }: NodeProps<Node<{ config: TemplateConfig }>> = $props();
</script>

<Wrapper title="Template" bgColor="green" color="white" name={data.config.name}>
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
