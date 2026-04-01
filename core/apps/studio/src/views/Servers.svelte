<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import More from "../components/icons/More.svelte";
    import AddServer from "../components/modals/AddServer.svelte";
    import {onMount} from "svelte";
    import {listAccounts} from "../bridge";

    type Servers = Record<string, {
        host: string,
        projects: Record<string, string[]>
    }>;

    let showAddServerModal = $state({show: false});
    let servers: Servers = $state({});

    onMount(async () => {
        const accounts = await listAccounts();

        const tmpServers: Servers = {};

        for (let i = 0; i < accounts.length; i += 1) {
            const account = accounts[i];

            if (account.project === "") {
                continue;
            }

            if (tmpServers[account.domain]) {
                if (tmpServers[account.domain].projects[account.project]) {
                    tmpServers[account.domain].projects[account.project].push(account.name);
                } else {
                    tmpServers[account.domain].projects[account.project] = [account.name];
                }
            } else {
                tmpServers[account.domain] = {
                    host: account.host,
                    projects: {
                        [account.project]: [account.name]
                    }
                }
            }
        }

        servers = tmpServers;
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
        {#each Object.entries(servers) as [domain, {host, projects}], i (i)}
            <li class="server">
                <span class="header">
                    <span>
                        <h2>{domain}</h2>
                        <a href="http://{host}">http://{host}</a>
                    </span>
                    <More/>
                </span>
                <h4>projects</h4>
                <ul>
                    {#each Object.entries(projects) as [project, accounts], i (i)}
                        <li>
                            <details>
                                <summary>
                                    {project}
                                </summary>
                                <h4>accounts</h4>
                                <ul>
                                    {#each accounts as account, i (i)}
                                        <li>{account}</li>
                                    {/each}
                                </ul>
                            </details>
                        </li>
                    {/each}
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
        width: 350px;
        height: 200px;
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
