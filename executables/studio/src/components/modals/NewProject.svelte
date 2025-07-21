<script lang="ts">
    import { getContext } from "svelte";
    import { newProject } from "../../bridge";
    import { open } from "@tauri-apps/plugin-dialog";
    import type { Project } from "../../types";
    import { setNewProject } from "../../utils/setNewProject";

    import Wrapper from "./Wrapper.svelte";

    const { setProject } = getContext("project") as {
        setProject(params: Project): void;
    };

    let { showNewProjectModal = $bindable() } = $props();
    let dest: { path: null | string } = $state({ path: null });

    let name = $state("");
    let domain = $state("");

    async function handleSelectDest() {
        const directory = await open({
            multiple: false,
            directory: true,
        });

        if (directory) {
            dest.path = directory;
        }
    }

    async function handleSubmit(e: SubmitEvent) {
        e.preventDefault();

        if (dest.path == null) {
            // todo: display error message that says user needs to
            // todo: select a destination.
        } else {
            try {
                const projPath = `${dest.path}/${name}`;
                const port = await newProject(projPath, domain);

                const project = await setNewProject(projPath, port);
                setProject(project);

                showNewProjectModal.show = false;
            } catch (err) {
                console.log(err);
            }
        }
    }
</script>

<!-- todo: should have option to pick from a "catalog" of sample projects
     todo: or copy from a git repo. -->

<Wrapper title="New Project" onclose={() => (showNewProjectModal.show = false)}>
    <form onsubmit={handleSubmit}>
        <label>
            Name:
            <input placeholder="my-project" bind:value={name} type="text" />
        </label>

        <label>
            Domain:
            <input
                placeholder="my.project.com"
                bind:value={domain}
                type="text"
            />
        </label>

        {#if dest.path}
            <p>Destination: {dest.path}</p>
        {/if}

        <button class="outline" onclick={handleSelectDest}>
            Select where your project should live.
        </button>

        <input type="submit" value="Create" />
    </form>
</Wrapper>

<style>
    p {
        font-size: 14px;
    }

    button {
        margin-bottom: 20px;
    }
</style>
