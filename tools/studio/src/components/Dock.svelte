<script lang="ts">
    import { getContext } from "svelte";
    import type { ParentView } from "../types";

    import Interaction from "./icons/Interaction.svelte";
    import Static from "./icons/Static.svelte";
    import Identity from "./icons/Identity.svelte";
    import Settings from "./icons/Settings.svelte";
    import Overview from "./icons/Overview.svelte";
    import Presentation from "./icons/Presentation.svelte";

    const view: {
        view: { parent: ParentView };
        setParent(params: ParentView): void;
    } = getContext("view");
</script>

<nav>
    <button
        onclick={() => view.setParent("presentation")}
        class={view.view.parent == "presentation" ? undefined : "nostyle"}
        aria-label="Presentation"
        title="Presentation"
    >
        <Presentation />
    </button>
    <button
        onclick={() => view.setParent("static")}
        class={view.view.parent == "static" ? undefined : "nostyle"}
        aria-label="Static"
        title="Static"
    >
        <Static />
    </button>
    <button
        onclick={() => view.setParent("interaction")}
        class={view.view.parent == "interaction" ? undefined : "nostyle"}
        aria-label="Interaction"
        title="Interaction"
    >
        <Interaction />
    </button>
    <button
        onclick={() => view.setParent("identity")}
        class={view.view.parent == "identity" ? undefined : "nostyle"}
        aria-label="Identity"
        title="Identity"
    >
        <Identity />
    </button>
    <button
        onclick={() => view.setParent("settings")}
        class={view.view.parent == "settings" ? undefined : "nostyle"}
        id="settings"
        aria-label="Settings"
        title="Settings"
    >
        <Settings />
    </button>
    <span class="right">
        <span></span>
        <button
            onclick={() => view.setParent("overview")}
            class={view.view.parent == "overview" ? undefined : "nostyle"}
            aria-label="Overview"
            title="Overview"
        >
            <Overview />
        </button>
    </span>
</nav>

<style>
    nav {
        background-color: white;
        box-shadow:
            0 4px 8px 0 rgba(0, 0, 0, 0.2),
            0 6px 20px 0 rgba(0, 0, 0, 0.19);
        border-radius: 10px;
        width: 500px;

        position: fixed;
        z-index: 1000;
        bottom: 20px;
        left: calc(50% - 250px);

        display: flex;
        align-items: center;
        justify-content: space-around;
        padding: 4px 10px;
    }

    .right {
        border-left: 1px solid lightgrey;
        height: 100%;
        width: fit-content;
    }

    .right > span {
        margin-right: 30px;
    }

    #settings {
        margin-right: -15px;
    }

    button {
        margin: 10px 0;
    }
</style>
