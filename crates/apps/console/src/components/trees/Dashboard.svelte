<script lang="ts">
    import { getContext } from "svelte";
    import type { DashboardChildren, Project } from "../../types";

    const view: {
        view: {
            dashboard: DashboardChildren;
        };
        setDashboardChild(params: DashboardChildren): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

<section id="left">
    <h4>Dashboard</h4>
    <nav>
        <button
            onclick={() => view.setDashboardChild("logs")}
            class={view.view.dashboard == "logs" ? undefined : "nostyle"}
        >
            Logs
        </button>
        <button
            onclick={() => view.setDashboardChild("system")}
            class={view.view.dashboard == "system" ? undefined : "nostyle"}
        >
            System
        </button>
        <button
            onclick={() => view.setDashboardChild("performance")}
            class={view.view.dashboard == "performance" ? undefined : "nostyle"}
        >
            Performance
        </button>
    </nav>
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

    nav > button {
        font-size: 11px;
    }
</style>
