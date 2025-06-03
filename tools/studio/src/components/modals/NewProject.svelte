<script lang="ts">
    import { getContext } from "svelte";
    import { newProject } from "../../bridge";
    import { open } from "@tauri-apps/plugin-dialog";
    import type { Project } from "../../types";
    import { setNewProject } from "../../utils/setNewProject";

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
                await newProject(projPath, domain);

                const project = await setNewProject(projPath);
                setProject(project);

                showNewProjectModal.show = false;
            } catch (err) {
                console.log(err);
            }
        }
    }
</script>

<section>
    <h2>New Project</h2>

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
</section>

<style>
    section {
        width: 560px;
        height: 460px;
        box-shadow:
            0 2px 8px 0 rgba(0, 0, 0, 0.2),
            0 4px 20px 0 rgba(0, 0, 0, 0.19);
        position: absolute;
        top: 200px;
        right: calc((100vw / 2) - 300px);
        border-radius: 10px;
        padding: 40px;
    }

    p {
        font-size: 14px;
    }

    button {
        margin-bottom: 20px;
    }
</style>
