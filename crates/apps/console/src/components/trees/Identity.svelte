<script lang="ts">
    import { getContext } from "svelte";
    import type { IdentityChildren, Project } from "../../types";

    const view: {
        view: {
            identity: IdentityChildren;
        };
        setIdentityChild(params: IdentityChildren): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");
</script>

<section id="left">
    <h4>Identity</h4>
    <nav>
        <button
            onclick={() => view.setIdentityChild("accounts")}
            class={view.view.identity == "accounts" ? undefined : "nostyle"}
        >
            Accounts
        </button>
        <button
            onclick={() => view.setIdentityChild("security")}
            class={view.view.identity == "security" ? undefined : "nostyle"}
        >
            Security
        </button>
        <button
            onclick={() => view.setIdentityChild("flags")}
            class={view.view.identity == "flags" ? undefined : "nostyle"}
        >
            Features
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
        width: 33%;
    }
</style>
