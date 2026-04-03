<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {onMount} from "svelte";
    import type {LogFields} from "../../types";
    import {appLogs} from "../../bridge";
    import {SvelteDate} from "svelte/reactivity";
    import {getProjectContext} from "../../project";

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    /* eslint-disable @typescript-eslint/no-explicit-any */

    let logs = $state([] as any[]);
    let currentLogLine: any | null = $state(null);

    /* eslint-enable @typescript-eslint/no-explicit-any */

    function getHuman(obj: LogFields): string {
        const keys = Object.keys(obj);

        return (
            keys.reduce((acc, curr, i) => {
                const isLast = i == keys.length - 1;

                return `${acc}${curr}=${obj[curr]}${isLast ? "" : ", "}`;
            }, "{") + "}"
        );
    }

    onMount(async () => {
        if (project && project.path) {
            const now = new SvelteDate();

            const to = now.toISOString();
            now.setHours(now.getHours() - 1);
            const from = now.toISOString();

            let newLogs = (
                await appLogs(
                    project.path,
                    `timestamp:[${from} TO ${to}}`,
                )
            ).map((logLine) => {
                const {fields, spans} = logLine;

                const humanFields = "fields=" + getHuman(fields[0]);
                const humanSpans =
                    "spans=[" +
                    spans.reduce((acc, curr, i) => {
                        const isLast = i == spans.length - 1;

                        return `${acc}${getHuman(curr)}${isLast ? "" : ", "}`;
                    }, "") +
                    "]";

                let service = "";

                if (spans[2]) {
                    if (spans[2].i && spans[2].nm) {
                        service = `${spans[2].name}-${spans[2].i}-${spans[2].nm}`;
                    } else {
                        service = `${spans[2].name}`;
                    }
                }

                return {
                    level: logLine.level[0],
                    timestamp: logLine.timestamp[0],
                    human: `${humanFields} ${humanSpans}`,
                    server: spans[0]?.env,
                    app: spans[1]?.domain,
                    service,
                    message: fields[0]?.message,

                    line: logLine,
                };
            });

            newLogs.sort((a, b) => {
                return b.timestamp < a.timestamp ? -1 : 1;
            });

            logs = newLogs;
        }
    });
</script>

<section id="logs">
    <section id="lines">
        {#each logs as logLine (logLine.timestamp)}
            <button onclick={() => (currentLogLine = logLine)}>
                {#if logLine.level === "TRACE"}
                    <span class="trace-lvl">{logLine.level}</span>
                {:else if logLine.level === "DEBUG"}
                    <span class="debug-lvl">{logLine.level}</span>
                {:else if logLine.level === "INFO"}
                    <span class="info-lvl">{logLine.level}</span>
                {:else if logLine.level === "WARN"}
                    <span class="warn-lvl">{logLine.level}</span>
                {:else if logLine.level === "ERROR"}
                    <span class="error-lvl">{logLine.level}</span>
                {/if}
                <span>{logLine.timestamp}</span>
                <span>{logLine.server}</span>
                <span>{logLine.app}</span>
                <span>{logLine.service}</span>
                <span>{logLine.message}</span>
            </button>
        {/each}
    </section>
    {#if currentLogLine}
        <section
                id="log-line-overview"
                class={currentLogLine.level.toLowerCase()}
        >
            <div id="log-line-header">
                <div>
                    <span
                            class={["badge", currentLogLine.level.toLowerCase()]}
                    >{currentLogLine.level}</span
                    >
                    <span>{currentLogLine.server}</span>
                    <span>{currentLogLine.app}</span>
                    <span>{currentLogLine.service}</span>
                </div>
                <div>
                    <span>
                        {`${new Date(currentLogLine.timestamp).toLocaleTimeString()} ${new Date(currentLogLine.timestamp).toLocaleDateString()}`}
                    </span>
                    <button onclick={() => (currentLogLine = null)}>X</button>
                </div>
            </div>
            <pre>{JSON.stringify(currentLogLine.line, null, 2)}</pre>
        </section>
    {/if}
</section>

<section class="right">
    <div class="right-header">
        <h5>Queries</h5>
        <button class="add">Add +</button>
    </div>

    <ul>
        <li>
            <button class="nostyle">Query 1</button>
        </li>
    </ul>
</section>

<style>
    section#logs {
        width: calc(100vw - 297px - 226px);
        height: calc(100vh - 41px);
    }

    #lines {
        overflow-y: auto;
        overflow-x: auto;
        height: 100%;
        width: 100%;
        display: flex;
        flex-direction: column;
        align-items: flex-start;
    }

    #lines > button {
        white-space: nowrap;
        font-family: monospace;
        padding: 3px 0;
        color: black;
        background-color: white;
        border: none;
        border-bottom: solid 1px lightgrey;
        min-width: calc(100% - 2px);
        align-items: flex-start;
        display: flex;
        gap: 10px;
        border-radius: unset;
    }

    #lines > button:hover {
        background-color: whitesmoke;
    }

    .trace-lvl {
        color: indigo;
        border-left: 3px solid indigo;
        padding-left: 4px;
    }

    .debug-lvl {
        color: blue;
        border-left: 3px solid blue;
        padding-left: 4px;
    }

    .info-lvl {
        color: green;
        border-left: 3px solid green;
        padding-left: 4px;
    }

    .warn-lvl {
        color: yellow;
        border-left: 3px solid yellow;
        padding-left: 4px;
    }

    .error-lvl {
        color: red;
        border-left: 3px solid red;
        padding-left: 4px;
    }

    .right {
        width: 225px;
        height: calc(100vh - 41px);
        overflow-y: auto;
        border-left: 1px solid lightgrey;
    }

    .right-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px 12px;
    }

    section#log-line-overview {
        height: 42vh;
        width: calc(100vw - 297px - 226px);
        position: absolute;
        bottom: 0;
        background-color: white;
        border-top-left-radius: 4px;
        border-top-right-radius: 4px;
    }

    section.trace {
        border-top: 9px solid indigo;
    }

    section.debug {
        border-top: 9px solid blue;
    }

    section.info {
        border-top: 9px solid green;
    }

    section.warn {
        border-top: 9px solid yellow;
    }

    section.error {
        border-top: 9px solid red;
    }

    #log-line-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        position: fixed;
        padding: 10px 0 10px 10px;
        width: calc(100vw - 297px - 226px - 30px);
        background-color: white;
    }

    #log-line-header > div {
        display: flex;
        gap: 12px;
        align-items: center;
    }

    #log-line-header > div > .badge {
        border-radius: 5px;
        padding: 4px 8px;
    }

    #log-line-header > div > .badge.trace {
        background-color: indigo;
        color: white;
    }

    #log-line-header > div > .badge.debug {
        background-color: blue;
        color: white;
    }

    #log-line-header > div > .badge.info {
        background-color: green;
        color: white;
    }

    #log-line-header > div > .badge.warn {
        background-color: yellow;
        color: black;
    }

    #log-line-header > div > .badge.error {
        background-color: red;
        color: white;
    }

    pre {
        padding: 50px 10px 10px 10px;
        overflow-y: auto;
        height: calc(100% - 60px);
    }

    ul {
        margin: 0;
    }

    ul > li > button {
        font-size: 12px;
    }
</style>
