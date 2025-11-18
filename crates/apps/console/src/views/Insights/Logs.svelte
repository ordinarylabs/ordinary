<script lang="ts">
    import { getContext, onMount } from "svelte";
    import type { LogFields, Project } from "../../types";
    import { getLogs } from "../../bridge";

    let project: { project: Project } = getContext("project");
    let logs = $state([] as any[]);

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
        if (project.project.path) {
            const now = new Date();

            const to = now.toISOString();
            now.setHours(now.getHours() - 1);
            const from = now.toISOString();

            let newLogs = (
                await getLogs(
                    project.project.path,
                    `timestamp:[${from} TO ${to}}`,
                )
            ).map((logLine) => {
                const { fields, spans } = logLine;

                const humanFields = "fields=" + getHuman(fields[0]);
                const humanSpans =
                    "spans=[" +
                    spans.reduce((acc, curr, i) => {
                        const isLast = i == spans.length - 1;

                        return `${acc}${getHuman(curr)}${isLast ? "" : ", "}`;
                    }, "") +
                    "]";

                return {
                    ...logLine,
                    human: `${humanFields} ${humanSpans}`,
                };
            });

            console.log(newLogs);

            newLogs.sort((a, b) => {
                return b.timestamp < a.timestamp ? -1 : 1;
            });

            logs = newLogs;
        }
    });
</script>

<section id="logs">
    {#each logs as logLine}
        <div>
            {#if logLine.level == "TRACE"}
                <span class="trace-lvl">{logLine.level}</span>
            {:else if logLine.level == "DEBUG"}
                <span class="debug-lvl">{logLine.level}</span>
            {:else if logLine.level == "INFO"}
                <span class="info-lvl">{logLine.level}</span>
            {:else if logLine.level == "WARN"}
                <span class="warn-lvl">{logLine.level}</span>
            {:else if logLine.level == "ERROR"}
                <span class="error-lvl">{logLine.level}</span>
            {/if}
            <span>{logLine.timestamp}</span>
            <span>{logLine.message}</span>
            <span>{logLine.human}</span>
        </div>
    {/each}
</section>

<section class="right">
    <div class="right-header">
        <h5>Queries</h5>
        <button class="add">Add +</button>
    </div>

    <ul>
        <li><button class="nostyle">Query 1</button></li>
    </ul>
</section>

<style>
    section#logs {
        width: calc(100vw - 297px - 226px);
        height: calc(100vh - 41px);
    }

    #logs {
        background-color: black;
        color: white;
        overflow-y: auto;
        overflow-x: auto;
    }

    #logs > div {
        white-space: nowrap;
        font-family: monospace;
        padding: 2px 8px;
    }

    .trace-lvl {
        color: indigo;
    }

    .debug-lvl {
        color: blue;
    }

    .info-lvl {
        color: green;
    }

    .warn-lvl {
        color: yellow;
    }

    .error-lvl {
        color: red;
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

    ul {
        margin: 0;
    }

    ul > li > button {
        font-size: 12px;
    }
</style>
