<script lang="ts">
    import {getContext, onMount} from "svelte";
    import type {ContentDefinition, ContentObject, Project} from "../types";
    import {getFileAsString} from "../bridge";
    import NewContentObj from "../components/modals/NewContentObj.svelte";
    import EditContent from "../components/modals/EditContent.svelte";
    import Edit from "../components/icons/Edit.svelte";
    import Delete from "../components/icons/Delete.svelte";
    import ContentTree from "../components/trees/Content.svelte";

    let view: { view: { content: string | null } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let content: { def: ContentDefinition | null; path: string | null } =
        $derived.by(() => {
            let cd: ContentDefinition | null = null;

            project.project.config?.content?.definitions?.forEach((def) => {
                if (def.name == view.view.content) {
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
                            // eslint-disable-next-line @typescript-eslint/no-unused-vars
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

        return {routes};
    });

    let objects: { list: ContentObject[] } = $state({list: []});

    onMount(() => {
        (async () => {
            if (project.project.path && content.path) {
                const contentJson = await getFileAsString(
                    project.project.path,
                    content.path,
                );

                objects.list = JSON.parse(contentJson);
            }
        })();
    });

    let showNewContentObjModal = $state({show: false});

    function addContentObj() {
        showNewContentObjModal.show = true;
    }

    let editContentIdx: { idx: number | null } = $state({idx: null});

    function editContent(idx: number) {
        editContentIdx.idx = idx;
    }
</script>

<ContentTree/>

{#if showNewContentObjModal.show && content.def}
    <NewContentObj bind:showNewContentObjModal def={content.def}
    ></NewContentObj>
{/if}

{#if editContentIdx.idx !== null && content.def}
    <EditContent
            bind:editContentIdx
            def={content.def}
            objects={objects.list.filter((v) => v.instance_of === content.def?.name)}
    />
{/if}

<section class="center">
    <span>
        {#if content.def}
            <h1>{content.def.name}</h1>
            <button onclick={addContentObj}>Add +</button>
        {/if}
    </span>
    {#each objects.list.filter((v) => v.instance_of === content.def?.name) as object, i (i)}
        <details class="content-object">
            <summary>
                <strong>{object.instance_of} {i + 1}</strong>
                <span class="content-object-actions">
                    <button><Delete/></button>
                    <button onclick={() => editContent(i)}><Edit/></button>
                </span>
            </summary>

            <!-- todo: should be OG previews instead of iframes -->
            <!-- ?? can click the OG preview to view the page in a browser -->
            <section class="previews">
                {#each templates.routes as {templateName, fieldName, cb}, i (i)}
                    <span>
                        {#if fieldName === "all"}
                            <h4>{templateName}</h4>
                            <iframe
                                    title="preview"
                                    src={`http://localhost:${project.project.port}${cb("")}`}
                            ></iframe>
                        {:else}
                            {#each object.fields as field (field.name)}
                                {#if fieldName === field.name}
                                    <h4>{templateName}</h4>
                                    <iframe
                                            title="preview"
                                            src={`http://localhost:${project.project.port}${cb(field.value)}`}
                                    ></iframe>
                                {/if}
                            {/each}
                        {/if}
                    </span>
                {/each}
            </section>
        </details>
    {/each}
</section>

<section class="right">
    <div class="right-header">
        <h5>Fields</h5>
        <button>
            <Edit/>
        </button>
    </div>
    <section>
        {#each content.def?.fields ?? [] as field (field.idx)}
            <div class="field">
                <strong>{field.name}</strong>
                {#if typeof field.kind == "string"}
                    {field.kind}
                {:else if field.kind.Timestamp}
                    Timestamp
                {:else if field.kind.Enum}
                    {field.kind.Enum.name} Enum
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
        width: calc(100vw - 450px);
        height: calc(100vh - 41px);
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

    .center > span {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 12px;
    }

    .content-object {
        padding: 10px;
        border: 1px solid lightgrey;
        border-radius: 10px;
        margin: 10px 10px;
        width: calc(100% - 40px);
    }

    .content-object > summary {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    .content-object-actions {
        display: flex;
        gap: 10px;
    }

    .previews {
        display: flex;
        width: 100%;
    }

    .previews > span {
        width: 100%;
        height: 100%;
    }

    iframe {
        width: calc(100% * 2);
        height: calc(100% * 2);

        -ms-zoom: 0.5;
        zoom: 0.5;
        -moz-transform: scale(0.5);
        transform: scale(0.5);
        -moz-transform-origin: 0 0;
        transform-origin: 0 0;
        -o-transform: scale(0.5);
        -o-transform-origin: 0 0;
        -webkit-transform: scale(0.5);
        -webkit-transform-origin: 0 0;
    }

    .field {
        display: flex;
        justify-content: space-between;
        font-size: 12px;
        padding: 12px;
    }
</style>
