<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {IdentityChildren} from "../../types";

    const view: {
        view: {
            identity: IdentityChildren;
        };
        setIdentityChild(params: IdentityChildren): void;
    } = getContext("view");
</script>

<section id="left">
    <h4>Identity</h4>
    <nav>
        <button
                class={view.view.identity === "accounts" ? undefined : "nostyle"}
                onclick={() => view.setIdentityChild("accounts")}
        >
            Accounts
        </button>
        <button
                class={view.view.identity === "security" ? undefined : "nostyle"}
                onclick={() => view.setIdentityChild("security")}
        >
            Security
        </button>
        <button
                class={view.view.identity === "flags" ? undefined : "nostyle"}
                onclick={() => view.setIdentityChild("flags")}
        >
            Flags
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
