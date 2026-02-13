<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import More from "../components/icons/More.svelte";
    import AddServer from "../components/modals/AddServer.svelte";
    import {onMount} from "svelte";
    import {listServers} from "../bridge";

    let showAddServerModal = $state({show: false});
    let servers: string[] = $state([]);

    onMount(async () => {
        servers = await listServers();
    })
</script>

{#if showAddServerModal.show}
    <AddServer bind:showAddServerModal/>
{/if}

<section id="servers">
    <div id="subheader">
        <h1>Servers</h1>
        <button aria-label="Add Server" class="nostyle add" onclick={() => showAddServerModal.show = true }
                title="Add Server">
            +
        </button>
    </div>

    <ul class="servers">
        <!-- eslint-disable-next-line @typescript-eslint/no-unused-vars -->
        {#each servers as server, i (i)}
            <li class="server">
                <span class="header">
                    <span>
                        <h2>localhost:8080</h2>
                        {server}
                    </span>
                    <More/>
                </span>
                <ul>
                    <li><strong>accounts:</strong> 1</li>
                    <li><strong>applications:</strong> 1</li>
                </ul>
            </li>
        {/each}
    </ul>
</section>

<style>
    section {
        width: calc(100% - 40px);
        padding: 0 20px;
        height: calc(100vh - 41px);
        overflow-y: auto;
    }

    #subheader {
        display: flex;
        justify-content: space-between;
        width: 100%;
    }

    #subheader > button {
        font-size: 24px;
        font-weight: 200;
    }

    ul.servers {
        display: flex;
        margin: 0;
        flex-wrap: wrap;
        gap: 10px;
    }

    li.server {
        border: 1px solid black;
        border-radius: 5px;
        width: 260px;
        height: 135px;
        padding: 20px;
    }

    li.server > span.header {
        display: flex;
        justify-content: space-between;
    }

    h2 {
        margin: 0 0 12px 0;
        font-size: 16px;
    }

    ul {
        margin: 0;
    }

    .server > ul > li {
        font-size: 12px;
    }
</style>
