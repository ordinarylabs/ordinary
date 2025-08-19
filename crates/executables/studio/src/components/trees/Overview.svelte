<script lang="ts">
    import { getContext } from "svelte";
    import type { OverviewChildren, Project } from "../../types";

    const view: {
        view: {
            overview: OverviewChildren;
        };
        setOverviewChild(params: OverviewChildren): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

<section id="left">
    <h4>Overview</h4>
    <nav>
        <button
            onclick={() => view.setOverviewChild("system")}
            class={view.view.overview == "system" ? undefined : "nostyle"}
        >
            System
        </button>
        <button
            onclick={() => view.setOverviewChild("performance")}
            class={view.view.overview == "performance" ? undefined : "nostyle"}
        >
            Performance
        </button>
        <button
            onclick={() => view.setOverviewChild("logs")}
            class={view.view.overview == "logs" ? undefined : "nostyle"}
        >
            Logs
        </button>
    </nav>
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 66px);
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
