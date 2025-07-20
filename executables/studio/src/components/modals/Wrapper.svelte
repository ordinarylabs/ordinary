<script lang="ts">
    import { type Snippet } from "svelte";

    let {
        title,
        children,
        onclose,
    }: {
        title: string;
        children: Snippet;
        onclose: () => void;
    } = $props();
</script>

<section>
    <span>
        <h2>{title}</h2>
        <span>
            <button onclick={onclose}>Close</button>
        </span>
    </span>

    {#if children}
        {@render children()}
    {/if}
</section>

<style>
    section {
        width: 560px;
        height: 460px;
        box-shadow:
            0 2px 8px 0 rgba(0, 0, 0, 0.2),
            0 4px 20px 0 rgba(0, 0, 0, 0.19);
        position: absolute;
        top: 200px;
        right: calc((100vw / 2) - 300px);
        border-radius: 10px;
        padding: 40px;
        z-index: 100;
        background-color: white;
        overflow: auto;
    }

    section > span {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }
</style>
