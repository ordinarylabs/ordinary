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
    import type {ContentDefinition} from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ definition: ContentDefinition }>> = $props();
</script>

<Wrapper
        title="Content"
        primaryColor="yellow"
        secondaryColor="white"
        name={data.definition.name}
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
