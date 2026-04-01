<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {type Snippet} from "svelte";

    let {
        isLoading = $bindable(),
        title,
        children,
        onclose,
    }: {
        isLoading: { loading: boolean };
        title: string;
        children: Snippet;
        onclose: () => void;
    } = $props();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div id="overlay" onclick={onclose}></div>

<section>
    <span>
        <h2>
            {title}
            {#if isLoading.loading}<div class="loader"></div>{/if}
        </h2>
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
        height: 590px;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        position: absolute;
        top: 180px;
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

    h2 {
        display: flex;
        align-items: center;
        gap: 12px;
    }

    .loader {
        border: 2px solid lightgrey;
        border-radius: 50%;
        border-top: 2px solid black;
        width: 14px;
        height: 14px;
        -webkit-animation: spin 1s linear infinite;
        animation: spin 1s linear infinite;
    }

    @-webkit-keyframes spin {
        0% {
            -webkit-transform: rotate(0deg);
        }
        100% {
            -webkit-transform: rotate(360deg);
        }
    }

    @keyframes spin {
        0% {
            transform: rotate(0deg);
        }
        100% {
            transform: rotate(360deg);
        }
    }

    #overlay {
        background-color: black;
        opacity: 0.4;
        position: fixed;
        width: 100vw;
        height: 100vh;
        top: 0;
        left: 0;
        z-index: 9;
    }
</style>
