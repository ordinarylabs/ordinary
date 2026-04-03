<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {getContext} from "svelte";
    import type {ContentDefinition, ContentObject} from "../types";
    import {getProjectContext, type Project} from "../project"
    import {getFileAsString} from "../bridge";
    import NewContentObj from "../components/modals/NewContentObj.svelte";
    import EditContentObj from "../components/modals/EditContentObj.svelte";
    import EditContentDef from "../components/modals/EditContentDef.svelte";
    import Edit from "../components/icons/Edit.svelte";
    import Delete from "../components/icons/Delete.svelte";
    import ContentTree from "../components/trees/Content.svelte";
    import {micromark} from "micromark";
    import {gfm, gfmHtml} from "micromark-extension-gfm";
    import {math, mathHtml} from "micromark-extension-math";
    import {setNewProject} from "../utils/setNewProject";
    import {ask} from "@tauri-apps/plugin-dialog";

    let view: { view: { content: string | null } } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);
    let setProject = getContext<(p: Project) => void>("setProject");

    let content: { def: ContentDefinition | null; path: string | null } =
        $derived.by(() => {
            let cd: ContentDefinition | null = null;

            project?.config.content?.definitions?.forEach((def) => {
                if (def.name == view.view.content) {
                    cd = def;
                }
            });

            return {
                def: cd,
                path: project?.config.content?.file_path ?? null,
            };
        });


    const objects = $derived.by(async () => {
        if (project && project.path && content.path) {
            const contentJson = await getFileAsString(
                project.path,
                content.path,
            );

            return (JSON.parse(contentJson) as ContentObject[]).filter((v) => v.instance_of === content.def?.name);
        }

        return [];
    });

    let showNewContentObjModal = $state({show: false});
    let editContentUuid = $state<{ uuid: string | null }>({uuid: null});
    let showEditContentDefModal = $state({show: false});

    function addContentObj() {
        showNewContentObjModal.show = true;
    }

    function editContentObj(uuid: string) {
        editContentUuid.uuid = uuid;
    }

    async function deleteContentObj(instanceOf: string, uuid: string) {
        if (project && project.path) {
            const answer = await ask("Are you sure you'd like to delete?", {
                title: "Delete",
                kind: "error"
            });

            if (answer) {
                await project.deleteContentObj(instanceOf, uuid);

                const updatedProject = await setNewProject(
                    project.path,
                    project.port,
                );
                setProject(updatedProject);
            }
        }
    }

    function openEditContentDefModal() {
        showEditContentDefModal.show = true;
    }
</script>

<ContentTree/>

{#if showNewContentObjModal.show && content.def}
    <NewContentObj bind:showNewContentObjModal def={content.def}
    ></NewContentObj>
{/if}

{#if editContentUuid.uuid !== null && content.def}
    {#await objects then objects}
        <EditContentObj
                bind:editContentUuid
                def={content.def}
                objects={objects}
        />
    {/await}
{/if}

{#if showEditContentDefModal.show && content.def}
    <EditContentDef bind:showEditContentDefModal def={content.def}
    ></EditContentDef>
{/if}

<section class="center">
    <span>
        {#if content.def}
            <h1>{content.def.name}</h1>
            <button onclick={addContentObj}>Add +</button>
        {/if}
    </span>
    {#await objects then objects}
        {#each objects as object, i (`${object.instance_of}-${i}`)}
            <details class="content-object">
                <summary>
                    <strong>{object.instance_of} {i + 1}</strong>
                    <span class="content-object-actions">
                    <button onclick={() => editContentObj(object.uuid)}><Edit/></button>
                    <button onclick={() => deleteContentObj(object.instance_of, object.uuid)}><Delete/></button>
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
    {/await}
</section>

<section class="right">
    <div class="right-header">
        <h5>Fields</h5>
        <button onclick={openEditContentDefModal}>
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
        overflow-y: auto;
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
        width: calc(100% - 42px);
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
