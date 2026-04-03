<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import type {Kind} from "../types";

    // todo: add all kinds
    const KINDS: Kind[] = [
        'String',
        'Markdown',
        'Json',
        'Url',
        'Bool',
        'I8',
        'U8',
        'I16',
        'U16',
        'I32',
        'U32',
        'I64',
        'U64',
        'F32',
        'F64',
        'Uuid',
        'Blob',
    ];

    let {
        name = $bindable(),
        kind = $bindable(),
    }: { name: string, kind: Kind; } = $props();
</script>

<div>
    <label>
        Name
        <input type="text" bind:value={name}/>
    </label>
    <label>
        Kind
        <select bind:value={kind}>
            {#each KINDS as k (k)}
                <option value={k}>{k}</option>
            {/each}
        </select>
    </label>
</div>

<style>
    div {
        display: flex;
        align-items: center;
        justify-content: start;
        flex-direction: row;
    }
</style>