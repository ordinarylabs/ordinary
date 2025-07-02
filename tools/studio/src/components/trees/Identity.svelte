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
            onclick={() => view.setIdentityChild("tokens")}
            class={view.view.identity == "tokens" ? undefined : "nostyle"}
        >
            Tokens
        </button>
        <button
            onclick={() => view.setIdentityChild("mfa")}
            class={view.view.identity == "mfa" ? undefined : "nostyle"}
        >
            MFA
        </button>
        <button
            onclick={() => view.setIdentityChild("password")}
            class={view.view.identity == "password" ? undefined : "nostyle"}
        >
            Password
        </button>
    </nav>
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: scroll;
    }
    nav {
        display: flex;
        padding: 8px 4px;
        border-bottom: 1px solid lightgrey;
        border-top: 1px solid lightgrey;
        justify-content: space-between;
    }

    h4 {
        margin-left: 12px;
    }

    nav > button {
        font-size: 11px;
    }
</style>
