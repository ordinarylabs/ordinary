<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {Project} from "../../types";
    import Wrapper from "./Wrapper.svelte";
    import {login, register} from "../../bridge";

    let project = getContext("project") as {
        project: Project;
        setProject(params: Project): void;
    };

    let {
        showAddServerModal = $bindable(),
    }: {
        showAddServerModal: { show: boolean };
    } = $props();

    let isLoading = $state({loading: false});

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();
        isLoading.loading = true;

        const formData = new FormData(e.currentTarget as HTMLFormElement);

        const action = formData.get("action");

        const domain = formData.get("domain");
        const account = formData.get("account");
        const password = formData.get("password");

        if (project.project.path && typeof domain == "string" && typeof account == "string" && typeof password == "string") {
            if (action === "register") {
                const inviteCode = formData.get("invite-code");
                if (typeof inviteCode == "string") await register({
                    host: domain,
                    account,
                    password,
                    inviteToken: inviteCode
                });
            } else {
                const mfaCode = formData.get("mfa-code");
                if (typeof mfaCode == "string") await login({host: domain, account, password, mfaCode});
            }
        }

        isLoading.loading = false;
        showAddServerModal.show = false;
    }

    let action = $state<"login" | "register">("login");

    const formId = "add-server";
</script>

<Wrapper
        bind:isLoading
        onclose={() => (showAddServerModal.show = false)}
        title="Add Server"
>
    <form id={formId} onsubmit={handleSubmit}>
        <div class="actions">
            <label class="action">
                Login
                <input bind:group={action} id="action" name="action" type="radio" value="login">
            </label>
            <label class="action">
                Register
                <input bind:group={action} id="action" name="action" type="radio" value="register">
            </label>
        </div>
        <label>
            Server
            <input id="domain" name="domain" placeholder="https://example.com" type="text"/>
        </label>
        <label>
            Account
            <input id="account" name="account" type="text"/>
        </label>
        <label>
            Password
            <input id="password" name="password" type="password"/>
        </label>
        {#if action === "register"}
            <label>
                Invite Code
                <input id="mfa-code" name="invite-code" type="text"/>
            </label>
        {:else if action === "login"}
            <label>
                MFA Code
                <input id="mfa-code" name="mfa-code" placeholder="000 000" type="text"/>
            </label>
        {/if}

        <input type="submit" value="{action}"/>
    </form>
</Wrapper>

<style>
    .actions {
        display: flex;
        gap: 8px;
    }

    .action {
        display: inline-block;
    }

    input[type="submit"] {
        margin-top: 10px;
        text-transform: capitalize;
    }
</style>
