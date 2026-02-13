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
    import type {ModelConfig} from "../../types";
    import Wrapper from "./Wrapper.svelte";

    let {data}: NodeProps<Node<{ config: ModelConfig }>> = $props();
</script>

<Wrapper
        title="Model"
        primaryColor="indigo"
        secondaryColor="white"
        name={data.config.name}
>
    <div class="node">
        <Handle
                style="top:80px"
                id="Insert"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Insert</div>
        </Handle>
        <Handle
                style="top:100px"
                id="Update"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Update</div>
        </Handle>
        <Handle
                style="top:120px"
                id="Get"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Get</div>
        </Handle>
        <Handle
                style="top:140px"
                id="Query"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Query</div>
        </Handle>
        <Handle
                style="top:160px"
                id="Search"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Search</div>
        </Handle>
        <Handle
                style="top:180px"
                id="Delete"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Delete</div>
        </Handle>

        <Handle
                style="top:200px"
                id="Reference"
                type="target"
                position={Position.Left}
        >
            <div class="left-handle-label">Reference</div>
        </Handle>

        <Handle
                style="overflow-y: unset; top: 80px"
                type="source"
                id="Trigger"
                position={Position.Right}
        >
            <div style="right: 56px;" class="right-handle-label">Trigger</div>
        </Handle>
        <Handle
                style="overflow-y: unset; top: 100px"
                type="source"
                id="Reference"
                position={Position.Right}
        >
            <div style="right: 78px;" class="right-handle-label">Reference</div>
        </Handle>
    </div>
</Wrapper>

<style>
    .left-handle-label {
        position: relative;
        left: 14px;
        bottom: 5px;
    }

    .right-handle-label {
        position: relative;
        bottom: 5px;
    }

    .node {
        padding: 30px;
        height: 100px;
    }
</style>
