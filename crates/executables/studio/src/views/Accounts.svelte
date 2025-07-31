<script lang="ts">
    import { getContext, onMount } from "svelte";
    import type { Project } from "../types";
    import { accountsList } from "../bridge";

    let project: { project: Project } = getContext("project");

    let accounts = $state([] as any[]);

    onMount(async () => {
        if (project.project.path) {
            accounts = await accountsList(project.project.path);
        }
    });
</script>

<div>
    <h1>Accounts</h1>

    <table>
        <tbody>
            <tr>
                <th>username</th>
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

<style>
    table,
    th,
    td {
        border: 1px solid black;
    }
</style>
