<script lang="ts">
    import { getContext, onMount } from "svelte";
    import type { Project } from "../../types";
    import { accountsList } from "../../bridge";
    import Edit from "../../components/icons/Edit.svelte";

    let project: { project: Project } = getContext("project");

    let accounts = $state([] as any[]);

    onMount(async () => {
        if (project.project.path) {
            accounts = await accountsList(project.project.path);
        }
    });
</script>

<section class="center">
    <div>
        <h1>Accounts</h1>

        <table>
            <tbody>
                <tr>
                    <th>name</th>
                    {#each project.project.config?.auth?.access_token.claims ?? [] as claim}
                        <th>{claim.name}</th>
                    {/each}
                </tr>
                {#each accounts as account}
                    <tr>
                        {#each account as field}
                            <td>{field}</td>
                        {/each}
                    </tr>
                {/each}
            </tbody>
        </table>
    </div>
</section>

<section class="right">
    <div class="right-header">
        <h5>Claims</h5>
        <button><Edit /></button>
    </div>
    <section>
        {#each project.project?.config?.auth?.access_token.claims ?? [] as field}
            <div class="field">
                <strong>{field.name}</strong>
                {#if typeof field.kind == "string"}
                    {field.kind}
                {:else if field.kind.Timestamp}
                    Timestamp
                {:else if field.kind.Enum}
                    {field.kind.Enum.name}:
                    {#each field.kind.Enum.opts as opt, i}
                        {i == 0 ? "" : " | "}{opt.name}
                    {/each}
                {:else if field.kind.Object}
                    Object
                {:else if field.kind.List}
                    {field.kind.List.kind} List
                {/if}
            </div>
        {/each}
    </section>
</section>

<style>
    .center {
        width: calc(100vw - 522px);
        height: calc(100vh - 41px);
    }

    .center > div {
        padding: 12px;
    }

    table {
        border-spacing: 0px;
        border: 1px solid lightgrey;
        width: 100%;
    }

    td,
    th {
        padding: 4px;
        border: 1px solid lightgrey;
    }

    .right {
        width: 225px;
        height: calc(100vh - 41px);
        overflow-y: auto;
        border-left: 1px solid lightgrey;
    }

    .right-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px;
    }

    h5 {
        margin-left: 8px;
    }

    .field {
        display: flex;
        justify-content: space-between;
        font-size: 12px;
        padding: 12px;
    }
</style>
