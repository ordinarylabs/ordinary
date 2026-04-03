<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import type {Component} from "svelte";
    import {getContext} from "svelte";
    import type {PresentationChildren} from "../../types";
    import {getProjectContext} from "../../project";
    import Brackets from "../icons/Brackets.svelte";
    import Html from "../icons/Html.svelte";
    import Braces from "../icons/Braces.svelte";
    import Text from "../icons/Text.svelte";
    import NewTemplate from "../modals/NewTemplate.svelte";
    import Ellipsis from "../icons/Ellipsis.svelte";

    const view: {
        view: { presentation: PresentationChildren; template: string };
        setPresentationChild(params: PresentationChildren): void;
        setTemplate(template: string): void;
    } = getContext("view");

    let ctx = getProjectContext();
    let project = $derived(ctx.project);

    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const MIME_ICONS: Record<string, Component<any, any>> = {
        "text/html": Html,
        "text/html; charset=utf-8": Html,
        "text/xml": Brackets,
        "application/rss+xml": Brackets,
        "text/plain": Text,
        "application/json": Braces,
        "application/jrd+json": Braces,
    };

    let showNewTemplateModal = $state({show: false});

    let moreDropdown: { templateName: null | string } = $state({
        templateName: null,
    });
</script>

{#if showNewTemplateModal.show}
    <NewTemplate bind:showNewTemplateModal/>
{/if}

<section id="left">
    <h4>Presentation</h4>
    <nav>
        <button
                class={view.view.presentation === "templates"
                ? undefined
                : "nostyle"}
                onclick={() => view.setPresentationChild("templates")}
        >
            Templates
        </button>
        <button
                class={view.view.presentation === "themes" ? undefined : "nostyle"}
                onclick={() => view.setPresentationChild("themes")}
        >
            Themes
        </button>
        <button
                class={view.view.presentation === "components"
                ? undefined
                : "nostyle"}
                onclick={() => view.setPresentationChild("components")}
        >
            Components
        </button>
    </nav>

    {#if view.view.presentation === "templates"}
        <ul>
            <li class="templates-header">
                <strong>Templates</strong>
                <button
                        aria-label="Add Template"
                        title="Add Template"
                        class="nostyle add"
                        onclick={() => (showNewTemplateModal.show = true)}
                >
                    +
                </button>
            </li>
            {#each project?.config.templates ?? [] as template (template.idx)}
                <li
                        class="{template.name === view.view.template
                        ? 'selected'
                        : undefined} template"
                >
                    <button
                            onclick={() => {
                            view.setTemplate(template.name);
                        }}
                            class="nostyle"
                    >
                        {#if MIME_ICONS[template.mime]}
                            {@const Icon = MIME_ICONS[template.mime]}
                            <Icon/>
                        {:else}
                            <Brackets/>
                        {/if}
                        <span>
                            {template.name}
                        </span>
                    </button>
                    <button
                            class="nostyle more"
                            onclick={() =>
                            (moreDropdown.templateName = template.name)}
                    >
                        <!-- todo: handle right clicking and this -->
                        <Ellipsis/>
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: auto;
        overflow-x: hidden;
    }

    h4 {
        margin-left: 12px;
    }

    nav {
        display: flex;
        padding: 8px 4px;
        border-bottom: 1px solid lightgrey;
        border-top: 1px solid lightgrey;
        justify-content: space-between;
    }

    nav > button {
        font-size: 11px;
    }

    ul {
        margin: 10px 4px;
    }

    li {
        padding: 3px 6px;
    }

    li.templates-header {
        margin-bottom: 10px;
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    li.template {
        height: 33px;
        display: flex;
        align-items: center;
        justify-content: space-between;
    }

    li.template > .more {
        align-items: center;
        padding: 0;
        border: 0;
        margin: 0 15px 0 0;
        display: none;
    }

    li.template:hover > .more {
        display: flex;
    }

    .more-dropdown {
        position: relative;
        right: -10px;
        top: 33px;
        background-color: white;
        box-shadow: 0 2px 8px 0 rgba(0, 0, 0, 0.2),
        0 4px 20px 0 rgba(0, 0, 0, 0.19);
        border-radius: 20px;
        font-size: 12px;
        width: 300px;
        padding: 4px 20px;
    }

    button.add {
        font-size: 16px;
        padding: 0 0 4px;
    }

    li.selected {
        background-color: lightgrey;
        width: unset;
        border-radius: 5px;
    }

    li > button {
        display: flex;
        align-items: center;
        gap: 4px;
    }
</style>
