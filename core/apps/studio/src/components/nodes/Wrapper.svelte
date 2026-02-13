<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import { type Snippet } from "svelte";

    type Title =
        | "Agent"
        | "Action"
        | "Template"
        | "Model"
        | "Identity"
        | "Content"
        | "Integration";

    let {
        title,
        name,
        primaryColor,
        // eslint-disable-next-line @typescript-eslint/no-unused-vars
        secondaryColor,
        children,
    }: {
        title: Title;
        name: string;
        primaryColor: string;
        secondaryColor: string;
        children: Snippet;
    } = $props();
</script>

<div class="wrapper">
    <div
        style="background-color: {primaryColor}; height: 14px; width: 100%;"
    ></div>
    <header>
        <strong>{title}</strong>
        <div>{name}</div>
    </header>
    <section>
        {#if children}
            {@render children()}
        {/if}
    </section>
</div>

<style>
    .wrapper {
        width: 195px;
        border-radius: 10px;
        border: 3px solid black;
        background-color: white;
    }
    header {
        padding: 10px;
    }
</style>
