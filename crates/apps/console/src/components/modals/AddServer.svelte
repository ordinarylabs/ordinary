<script lang="ts">
    import {getContext} from "svelte";
    import type {Project} from "../../types";
    import Wrapper from "./Wrapper.svelte";
    import {login} from "../../bridge";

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

        const domain = formData.get("domain");
        const account = formData.get("account");
        const password = formData.get("password");
        const mfaCode = formData.get("mfa-code");

        if (project.project.path && typeof domain == "string" && typeof account == "string" && typeof password == "string" && typeof mfaCode == "string") {
            await login([domain, account, password, mfaCode]);
        }

        isLoading.loading = false;
        showAddServerModal.show = false;
    }

    const formId = "add-server";
</script>

<Wrapper
        bind:isLoading
        onclose={() => (showAddServerModal.show = false)}
        title="Add Server"
>
    <form id={formId} onsubmit={handleSubmit}>
        <label>
            Server
            <input id="domain" name="domain" placeholder="https://example.com" type="text"/>
        </label>
        <label>
            Account
            <input id="account" name="account" placeholder="root" type="text"/>
        </label>
        <label>
            Password
            <input id="password" name="password" type="password"/>
        </label>
        <label>
            MFA Code
            <input id="mfa-code" name="mfa-code" placeholder="000 000" type="text"/>
        </label>

        <input type="submit" value="Login"/>
    </form>
</Wrapper>

<style>
    input[type="submit"] {
        margin-top: 10px;
    }
</style>
