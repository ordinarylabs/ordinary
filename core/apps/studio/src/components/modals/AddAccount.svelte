<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import Wrapper from "./Wrapper.svelte";
    import {login, register} from "../../bridge";

    let {
        addAccountModalVisibility = $bindable(),
    }: { addAccountModalVisibility: { show: boolean } } = $props();

    let mode = $state<"register" | "confirm" | "login">("register");

    let host = $state("");
    let account = $state("");
    let password = $state("");

    let inviteToken = $state("");
    let mfaCode = $state("");

    let qrCodeSvg = $state("");
    let recoveryCodes = $state<RegExpMatchArray | null>(null);

    let isLoading = $state({loading: false});

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();

        isLoading.loading = true;

        if (mode === "register") {
            await register({host, account, password, inviteToken});
            isLoading.loading = false;
        } else if (mode === "login" || mode === "confirm") {
            await login({host, account, password, mfaCode});
            addAccountModalVisibility.show = false;
        }
    }
</script>

<Wrapper
        bind:isLoading
        title="Add Account"
        onclose={() => (addAccountModalVisibility.show = false)}
>
    <h3>Register</h3>
    <form onsubmit={handleSubmit}>
        {#if mode === "register" || mode === "login"}
            <label>
                Host
                <input placeholder="api.example.com" bind:value={host} type="text"/>
            </label>
            <label>
                Account
                <input
                        placeholder="account"
                        bind:value={account}
                        type="text"
                />
            </label>
            <label>
                Password
                <input
                        placeholder="*************"
                        bind:value={password}
                        type="password"
                />
            </label>
        {/if}

        {#if mode === "confirm" && qrCodeSvg.length > 0 && recoveryCodes != null}
            <img alt="MFA QR Code" src="data:image/svg+xml;base64, {qrCodeSvg}"/>

            <ul>
                {#each recoveryCodes as code (code)}
                    <li>code</li>
                {/each}
            </ul>
        {/if}

        {#if mode === "register"}
            <label>
                Invite Token
                <input
                        placeholder="AAAAAGnMWTo..."
                        bind:value={inviteToken}
                        type="text"
                />
            </label>
        {:else if mode === "login" || mode === "confirm"}
            <label>
                MFA Code
                <input
                        placeholder="123123"
                        bind:value={mfaCode}
                        type="text"
                />
            </label>
        {/if}

        <input type="submit" value={mode}/>
    </form>

    {#if mode === "register"}
        <p>Already have an account?
            <button onclick={() => mode = "login"}>Login</button>
            instead.
        </p>
    {:else if mode === "login"}
        <p>Don't have an account?
            <button onclick={() => mode = "register"}>Register</button>
            instead.
        </p>
    {/if}
</Wrapper>

<style>
    input[type="submit"] {
        text-transform: capitalize;
    }

    p {
        margin-top: 38px;
        text-align: center;
        font-size: 14px;
    }
</style>
