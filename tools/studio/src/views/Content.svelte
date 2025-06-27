<script lang="ts">
    import { getContext, onMount } from "svelte";
    import type {
        ContentDefinition,
        ContentObject,
        Kind,
        ParentView,
        Project,
        TemplateConfig,
    } from "../types";
    import { getFileAsString } from "../bridge";
    import NewContent from "../components/modals/NewContent.svelte";
    import Edit from "../components/icons/edit.svelte";
    import Delete from "../components/icons/delete.svelte";

    let { view }: { view: { view: [ParentView, string] } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let content: { def: ContentDefinition | null; path: string | null } =
        $derived.by(() => {
            let cd: ContentDefinition | null = null;

            project.project.config?.content?.definitions?.forEach((def) => {
                if (def.name == view.view[1]) {
                    cd = def;
                }
            });

            return {
                def: cd,
                path: project.project.config?.content?.file_path ?? null,
            };
        });

    let templates: {
        routes: {
            templateName: string;
            fieldName: string;
            cb: (bindings: string) => string;
        }[];
    } = $derived.by(() => {
        const routes =
            project.project.config?.templates?.reduce<
                {
                    templateName: string;
                    fieldName: string;
                    cb: (bindings: string) => string;
                }[]
            >((acc, curr) => {
                const c = curr.content?.find(
                    (c) => c.name == content.def?.name,
                );

                if (c?.all) {
                    return [
                        ...acc,
                        {
                            templateName: curr.name,
                            fieldName: "all",
                            cb: (_: string) => curr.route,
                        },
                    ];
                } else {
                    const bound = c?.fields.find((f) => f.bind?.Segment);

                    if (bound) {
                        return [
                            ...acc,
                            {
                                templateName: curr.name,
                                fieldName: bound?.name,
                                cb: (val: string) =>
                                    curr.route.replace(
                                        `{${bound?.bind?.Segment?.name}}`,
                                        val,
                                    ),
                            },
                        ];
                    }
                }

                return acc;
            }, []) ?? [];

        return { routes };
    });

    let objects: { list: ContentObject[] } = $state({ list: [] });

    onMount(() => {
        (async () => {
            if (project.project.path && content.path) {
                const contentJson = await getFileAsString(
                    project.project.path,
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
</script>

{#if showNewContentModal.show && content.def}
    <NewContent bind:showNewContentModal def={content.def}></NewContent>
{/if}

<section class="center">
    <h1>{content.def?.name}</h1>
    {#each objects.list.filter((v) => v.instance_of == content.def?.name) as object, i}
        <details class="content-object">
            <summary>
                <div>
                    <strong>{object.instance_of} {i + 1}</strong>
                    <span class="content-object-actions"
                        ><Delete /><Edit /></span
                    >
                </div>
            </summary>

            {#each templates.routes as { templateName, fieldName, cb }}
                {#if fieldName == "all"}
                    <strong>{templateName}</strong>
                    <iframe
                        title="preview"
                        src={`http://localhost:${project.project.port}${cb("")}`}
                    ></iframe>
                {:else}
                    {#each object.fields as field}
                        {#if fieldName == field.name}
                            <strong>{templateName}</strong>
                            <iframe
                                title="preview"
                                src={`http://localhost:${project.project.port}${cb(field.value)}`}
                            ></iframe>
                        {/if}
                    {/each}
                {/if}
            {/each}
        </details>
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

<style>
    h1 {
        text-transform: capitalize;
        margin-left: 10px;
    }
    .content-object {
        padding: 10px;
        border: 1px solid lightgrey;
        border-radius: 10px;
        margin: 10px 10px;
        width: calc(100% - 40px);
    }

    .content-object > summary > div {
        display: flex;
        justify-content: space-between;
    }

    .content-object > summary > div > strong {
        text-transform: capitalize;
    }

    .content-object-actions {
        display: flex;
        gap: 10px;
    }

    iframe {
        width: 100%;
        height: 600px;
    }
</style>
