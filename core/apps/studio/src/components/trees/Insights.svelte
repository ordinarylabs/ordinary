<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {InsightsChildren} from "../../types";
    import {getProjectContext} from "../../project";

    const view: {
        view: {
            insights: InsightsChildren;
        };
        setDashboardChild(params: InsightsChildren): void;
    } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let assetPaths: { paths: string[] } = getContext("assetPaths");

    let filteredPaths = $derived.by(() => {
        return assetPaths.paths.filter((path) => {
            const ext = path.split(".").at(-1);

            switch (ext) {
                // todo: support more media types
                case "gif":
                case "svg":
                case "jpg":
                case "jpeg":
                case "png":
                case "webp": {
                    return true;
                }
            }
        });
    });
</script>

<section id="left">
    <h4>Insights</h4>
    <nav>
        <button
                class={view.view.insights === "metrics" ? undefined : "nostyle"}
                onclick={() => view.setDashboardChild("metrics")}
        >
            Metrics
        </button>
        <button
                class={view.view.insights === "logs" ? undefined : "nostyle"}
                onclick={() => view.setDashboardChild("logs")}
        >
            Logs
        </button>
        <button
                class={view.view.insights === "traces" ? undefined : "nostyle"}
                onclick={() => view.setDashboardChild("traces")}
        >
            Traces
        </button>
    </nav>
    <div class="dropdowns">
        <h6>Applications</h6>
        <details>
            <summary>ordinary.so <input type="checkbox"/></summary>
            <details>
                <summary>Content <input type="checkbox"/></summary>
                <ul>
                    {#each project?.config.content?.definitions ?? [] as def (def.idx)}
                        <li>{def.name} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Assets <input type="checkbox"/></summary>
                <ul>
                    {#each filteredPaths ?? [] as path (path)}
                        <li>{path} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Templates <input type="checkbox"/></summary>
                <ul>
                    {#each project?.config.templates ?? [] as template (template.idx)}
                        <li>{template.name} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Actions <input type="checkbox"/></summary>
                <ul>
                    {#each project?.config.actions ?? [] as action (action.idx)}
                        <li>{action.name} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Models <input type="checkbox"/></summary>
                <ul>
                    {#each project?.config.models ?? [] as model (model.idx)}
                        <li>{model.name} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Integrations <input type="checkbox"/></summary>
                <ul>
                    {#each project?.config.integrations ?? [] as integration (integration.idx)}
                        <li>{integration.name} <input type="checkbox"/></li>
                    {/each}
                </ul>
            </details>
            <details>
                <summary>Accounts <input type="checkbox"/></summary>
            </details>
            <details>
                <summary>Administration <input type="checkbox"/></summary>
            </details>
        </details>

        <h6>Servers</h6>
        <details>
            <summary>localhost:8080 <input type="checkbox"/></summary>
        </details>
    </div>
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: auto;
    }

    nav {
        display: flex;
        padding: 8px 4px;
        border-bottom: 1px solid lightgrey;
        border-top: 1px solid lightgrey;
        justify-content: space-around;
    }

    h4 {
        margin-left: 12px;
    }

    h6 {
        margin: 0 8px;
    }

    nav > button {
        font-size: 11px;
        width: 33%;
    }

    .dropdowns {
        padding: 8px 0;
    }

    details {
        margin-left: 12px;
    }

    summary {
        font-size: 12px;
    }

    li {
        font-size: 12px;
    }

    input[type="checkbox"] {
        margin: 0;
        padding: 0;
    }
</style>
