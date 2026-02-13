<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";
    import {onMount} from "svelte";

    let editorElement: HTMLElement;
    let {editor = $bindable()}: { editor: ace.Editor | null } = $props();

    onMount(() => {
        editor = ace.edit(editorElement);
        editor.setTheme("ace/theme/monokai");
    });
</script>

<section bind:this={editorElement}></section>

<style>
    section {
        width: 100%;
        height: 100%;
    }
</style>
