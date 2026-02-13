<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext, onMount} from "svelte";
    import type {ContentDefinition, ContentObject, Project} from "../types";
    import {getFileAsString} from "../bridge";
    import NewContentObj from "../components/modals/NewContentObj.svelte";
    import EditContent from "../components/modals/EditContent.svelte";
    import Edit from "../components/icons/Edit.svelte";
    import Delete from "../components/icons/Delete.svelte";
    import ContentTree from "../components/trees/Content.svelte";
    import {micromark} from "micromark";
    import {gfm, gfmHtml} from "micromark-extension-gfm";
    import {math, mathHtml} from "micromark-extension-math";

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

    let currObjects = $derived(objects.list.filter((v) => v.instance_of === content.def?.name));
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
            objects={currObjects}
    />
{/if}

<section class="center">
    <span>
        {#if content.def}
            <h1>{content.def.name}</h1>
            <button onclick={addContentObj}>Add +</button>
        {/if}
    </span>
    {#each currObjects as object, i (`${object.instance_of}-${i}`)}
        <details class="content-object">
            <summary>
                <strong>{object.instance_of} {i + 1}</strong>
                <span class="content-object-actions">
                    <button onclick={() => editContent(i)}><Edit/></button>
                    <button><Delete/></button>
                </span>
            </summary>

            <section>
                <h2>Preview</h2>

                {#each content.def?.fields ?? [] as field (field.idx)}
                    <h3>{field.name}</h3>
                    {#if typeof field.kind === "string"}
                        {#if field.kind === "Markdown"}
                            <span class="markdown">
                                <!-- eslint-disable-next-line svelte/no-at-html-tags-->
                                {@html micromark(object.fields.find((o) => o.name === field.name)?.value, {
                                    extensions: [gfm(), math()],
                                    htmlExtensions: [gfmHtml(), mathHtml()]
                                })}
                            </span>
                        {:else}
                            <pre>{object.fields.find((o) => o.name === field.name)?.value}</pre>
                        {/if}
                    {:else}
                        <pre>{JSON.stringify(object.fields.find((o) => o.name === field.name)?.value, null, 2)}</pre>
                    {/if}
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
        height: calc(100vh - 41px - 25px);
        overflow-y: scroll;
        padding-bottom: 25px;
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

    .field {
        display: flex;
        justify-content: space-between;
        font-size: 12px;
        padding: 12px;
    }
</style>
