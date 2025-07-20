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
        color,
        bgColor,
        children,
    }: {
        title: Title;
        name: string;
        color: string;
        bgColor: string;
        children: Snippet;
    } = $props();
</script>

<div
    class="wrapper"
    style="background-color: {bgColor}; color: {color}; border-bottom: 1px solid {color}"
>
    <header>
        <strong>{title}</strong>
        <p>{name}</p>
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
        border: 2px solid black;
    }
    header {
        padding: 10px;
        display: flex;
    }
</style>
