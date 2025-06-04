<script lang="ts">
    import { getContext, onMount } from "svelte";
    import type {
        ContentDefinition,
        ContentObject,
        ParentView,
        Project,
    } from "../types";
    import { getFileAsString } from "../bridge";
    import NewContent from "../components/modals/NewContent.svelte";

    let { view }: { view: { view: [ParentView, string] } } = getContext("view");
    let {
        project: { path: projPath, config, port },
    }: { project: Project } = getContext("project");

    let content: { def: ContentDefinition | null; path: string | null } =
        $derived.by(() => {
            let cd: ContentDefinition | null = null;

            config?.content?.definitions?.forEach((def) => {
                if (def.name == view.view[1]) {
                    cd = def;
                }
            });

            return { def: cd, path: config?.content?.file_path ?? null };
        });

    let objects: { list: ContentObject[] } = $state({ list: [] });

    onMount(() => {
        (async () => {
            if (projPath && content.path) {
                const contentJson = await getFileAsString(
                    projPath,
                    content.path,
                );

                const contentObjs: ContentObject[] = JSON.parse(contentJson);
                objects.list = contentObjs;
            }
        })();
    });

    let showNewContentModal = $state({ show: false });

    function addContent() {
        showNewContentModal.show = true;
    }

    // todo: recurse over the definition to construct the tree
</script>

{#if showNewContentModal.show && content.def}
    <NewContent bind:showNewContentModal def={content.def}></NewContent>
{/if}

<section class="center">
    {#each objects.list as object}
        {#if object.instance_of == content.def?.name}
            {#each object.fields as field}
                <label>
                    {field.name}
                    <input type="text" value={field.value} />
                </label>
            {/each}
        {/if}
    {/each}
</section>

<section class="right">
    <div class="right-header">
        <h4>{content.def?.name}</h4>
        <button onclick={addContent}>Add +</button>
    </div>
    <section>
        {#each content.def?.fields ?? [] as field}
            <div>
                <input type="text" value={field.name} />
                {#if typeof field.kind == "string"}
                    {field.kind}
                {:else if field.kind.Timestamp}
                    Timestamp ({field.kind.Timestamp.unit})
                {:else if field.kind.Enum}
                    Enum {field.kind.Enum.name}
                {:else if field.kind.Object}
                    Object
                {:else if field.kind.List}
                    List ({field.kind.List.kind})
                {/if}
            </div>
        {/each}
    </section>
</section>
