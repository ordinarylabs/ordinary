<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {onMount} from "svelte";
    import type {Field} from "../types";
    import Self from "./FieldInput.svelte";

    /* eslint-disable @typescript-eslint/no-explicit-any */

    let {
        field,
        formId,
        value = $bindable(),
    }: { field: Field; value: any; formId: string } = $props();

    let list: [Field, any][] = $state([]);
    let object: [Field, any][] = $state([]);
    let datetime: string = $state("");

    /* eslint-enable @typescript-eslint/no-explicit-any */

    onMount(() => {
        if (typeof field.kind != "string" && field.kind.Object) {
            field.kind.Object.fields.sort((a, b) => a.idx - b.idx);
            field.kind.Object.fields.forEach((field) => {
                object.push([field, value?.[field.name] ?? null]);
            });
        } else if (typeof field.kind != "string" && field.kind.List) {
            const kind = field.kind.List.kind;

            // eslint-disable-next-line @typescript-eslint/no-explicit-any
            (value ?? []).forEach((val: any, i: number) => {
                list.push([
                    {
                        idx: i, // unused
                        name: "",
                        kind,
                    },
                    val,
                ]);
            });
        } else if (typeof field.kind !== "string" && field.kind.Timestamp) {
            const date = (() => {
                    switch (field.kind.Timestamp.unit) {
                        case "Seconds": {
                            return new Date(value * 1000);
                        }
                        default: {
                            return null;
                        }
                    }
                }
            )();

            if (date) {
                datetime = date.toISOString().slice(0, 19);
            }
        } else if (typeof field.kind === "string" && field.kind === "Uuid") {
            if (value === null) {
                value = crypto.randomUUID();
            }
        }
    });

    function addListField(e: Event) {
        e.preventDefault();

        if (typeof field.kind != "string" && field.kind.List) {
            list.push([
                {
                    idx: 0, // unused
                    name: "",
                    kind: field.kind.List.kind,
                },
                null,
            ]);
        }
    }

    function removeListByIndex(index: number) {
        list.splice(index, 1);
    }

    $effect(() => {
        if (typeof field.kind != "string") {
            if (field.kind.List) {
                // eslint-disable-next-line @typescript-eslint/no-unused-vars
                value = list.map(([_, val]) => val);
            } else if (field.kind.Object) {
                // eslint-disable-next-line @typescript-eslint/no-explicit-any
                value = object.reduce<Record<string, any>>(
                    (acc, [field, val]) => {
                        acc[field.name] = val;
                        return acc;
                    },
                    {},
                );
            } else if (field.kind.Timestamp) {
                const msOffset = new Date().getTimezoneOffset() * 60 * 1000;
                const ms = new Date(datetime).getTime() - msOffset;

                switch (field.kind.Timestamp.unit) {
                    case "Seconds": {
                        value = ms / 1000;
                    }
                }
            }
        }
    });
</script>

{#if typeof field.kind === "string"}
    <label>
        {field.name}
        {#if field.kind === "Void"}
            <!-- none -->
        {:else if field.kind === "Bool"}
            <input type="checkbox" bind:value/>
        {:else if field.kind === "I8"}
            <input type="number" min="-128" max="127" bind:value/>
        {:else if field.kind === "U8"}
            <input type="number" min="0" max="255" bind:value/>
        {:else if field.kind === "I16"}
            <input type="number" min="-32768" max="32767" bind:value/>
        {:else if field.kind === "U16"}
            <input type="number" min="0" max="65535" bind:value/>
        {:else if field.kind === "I32"}
            <input
                    type="number"
                    min="-2147483648"
                    max="2147483647"
                    bind:value
            />
        {:else if field.kind === "U32"}
            <input type="number" min="0" max="4294967295" bind:value/>
        {:else if field.kind === "I64"}
            <input
                    type="number"
                    min="-9223372036854775808"
                    max="9223372036854775807"
                    bind:value
            />
        {:else if field.kind === "U64"}
            <input type="number" min="0" max="18446744073709551615" bind:value/>
        {:else if field.kind === "F32"}
            <input type="number" bind:value/>
        {:else if field.kind === "F64"}
            <input type="number" bind:value/>
        {:else if field.kind === "Uuid"}
            <input type="text" disabled bind:value/>
        {:else if field.kind === "String"}
            <input type="text" bind:value/>
        {:else if field.kind === "Url"}
            <input type="url" placeholder="https://example.com" bind:value/>
        {:else if field.kind === "Markdown"}
            <textarea form={formId} bind:value></textarea>
        {/if}
    </label>
{:else if field.kind.Timestamp}
    <label>
        {field.name} (UTC)
        {#if field.kind.Timestamp.unit === "Seconds"}
            <input type="datetime-local" bind:value={datetime} step="1"/>
        {/if}
    </label>
{:else if field.kind.Enum}
    <select bind:value>
        {#each field.kind.Enum.opts as option (option.idx)}
            <option value={option}>{option}</option>
        {/each}
    </select>
{:else if field.kind.List}
    <div class="list-header">
        <h4>{field.name}</h4>
        <button onclick={addListField}>+</button>
    </div>
    <section class="outline">
        {#each list as [nestedField], i (nestedField.idx)}
            <div class="list-element">
                <Self field={nestedField} {formId} bind:value={list[i][1]}/>
                <button
                        onclick={(e) => {
                        e.preventDefault();
                        removeListByIndex(i);
                    }}>x
                </button
                >
            </div>
        {/each}
    </section>
{:else if field.kind.Object}
    <h4>{field.name}</h4>
    <section class="outline">
        {#each object as [nestedField], i (nestedField.idx)}
            <Self field={nestedField} {formId} bind:value={object[i][1]}/>
        {/each}
    </section>
{/if}

<style>
    button {
        height: fit-content;
    }

    .list-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }

    .list-element {
        display: flex;
        align-items: center;
    }

    .outline {
        border: 1px solid lightgrey;
        padding: 10px;
        border-radius: 10px;
        margin-bottom: 20px;
    }

    label {
        font-weight: bold;
    }

    textarea {
        height: 200px;
        margin-top: 8px;
    }
</style>
