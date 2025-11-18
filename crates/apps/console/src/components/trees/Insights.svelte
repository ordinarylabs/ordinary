<script lang="ts">
    import { getContext } from "svelte";
    import type { InsightsChildren, Project } from "../../types";

    const view: {
        view: {
            insights: InsightsChildren;
        };
        setDashboardChild(params: InsightsChildren): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

<section id="left">
    <h4>Insights</h4>
    <nav>
        <button
            onclick={() => view.setDashboardChild("metrics")}
            class={view.view.insights == "metrics" ? undefined : "nostyle"}
        >
            Metrics
        </button>
        <button
            onclick={() => view.setDashboardChild("logs")}
            class={view.view.insights == "logs" ? undefined : "nostyle"}
        >
            Logs
        </button>
        <button
            onclick={() => view.setDashboardChild("traces")}
            class={view.view.insights == "traces" ? undefined : "nostyle"}
        >
            Traces
        </button>
    </nav>
    <div class="dropdowns">
        <h6>Applications</h6>
        <details>
            <summary>ordinary.so</summary>
            <details>
                <summary>Templates</summary>
            </details>
            <details>
                <summary>Actions</summary>
            </details>
            <details>
                <summary>Models</summary>
            </details>
            <details>
                <summary>Integrations</summary>
            </details>
            <details>
                <summary>Accounts</summary>
            </details>
            <details>
                <summary>Administration</summary>
            </details>
        </details>

        <h6>Servers</h6>
        <details><summary>localhost:8080</summary></details>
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
</style>
