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
    import type {IntegrationConfig} from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ config: IntegrationConfig }>> = $props();
</script>

<Wrapper
        title="Integration"
        primaryColor="orange"
        secondaryColor="white"
        name={data.config.name}
>
    <div class="node">
        <Handle type="target" position={Position.Left}/>
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
