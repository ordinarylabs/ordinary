<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {Handle, type Node, type NodeProps, Position,} from "@xyflow/svelte";
    import type {AuthConfig} from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ config: AuthConfig; action: string }>> =
        $props();
</script>

<Wrapper
        name={data.action}
        primaryColor="blue"
        secondaryColor="white"
        title="Identity"
>
    <div class="node">
        <Handle position={Position.Left} type="target"/>
        {#if data.action === "register"}
            <Handle type="source" position={Position.Right}/>
        {/if}
    </div>
</Wrapper>

<style>
    .node {
        padding: 10px;
    }
</style>
