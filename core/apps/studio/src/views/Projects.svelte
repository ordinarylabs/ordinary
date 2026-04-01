<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import More from "../components/icons/More.svelte";
    import type {AccountMeta} from "../types";
    import {onMount} from "svelte";
    import {listAccounts} from "../bridge";

    let accountsList = $state<AccountMeta[]>([]);

    onMount(async () => {
        accountsList = await listAccounts();
    })

    let projectsList = $derived.by(() =>
        [...new Set(accountsList.filter((account) => account.project !== "").map((account) => account.project))].sort()
    );
</script>

<section id="projects">
    <div id="subheader">
        <h1>Projects</h1>
        <button
                aria-label="Add Project"
                class="nostyle add"
                title="Add Project"
        >
            +
        </button>
    </div>

    <ul class="projects">
        {#each projectsList as project, i (i)}
            <li class="project">
                <span class="header">
                    <h2>{project}</h2>
                    <More/>
                </span>
                <ul>
                    <li><strong>templates:</strong> 1</li>
                    <li><strong>actions:</strong> 1</li>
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

    ul.projects {
        display: flex;
        margin: 0;
        flex-wrap: wrap;
        gap: 10px;
    }

    li.project {
        border: 1px solid black;
        border-radius: 5px;
        width: 260px;
        height: 135px;
        padding: 20px;
    }

    li.project > span.header {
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

    .project > ul > li {
        font-size: 12px;
    }
</style>
