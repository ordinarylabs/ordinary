<script lang="ts">
    import { getContext } from "svelte";
    import type { Component } from "svelte";
    import type { PresentationChildren, Project } from "../../types";
    import Brackets from "../icons/Brackets.svelte";
    import Document from "../icons/Document.svelte";
    import Braces from "../icons/Braces.svelte";
    import Text from "../icons/Text.svelte";
    import NewTemplate from "../modals/NewTemplate.svelte";

    const view: {
        view: { presentation: PresentationChildren; template: string };
        setPresentationChild(params: PresentationChildren): void;
        setTemplate(template: string): void;
    } = getContext("view");

    let project: { project: Project } = getContext("project");

    const MIME_ICONS: Record<string, Component<any, any>> = {
        "text/html": Document,
        "text/html; charset=utf-8": Document,
        "text/xml": Brackets,
        "application/rss+xml": Brackets,
        "text/plain": Text,
        "application/json": Braces,
        "application/jrd+json": Braces,
    };

    let showNewTemplateModal = $state({ show: false });
</script>

{#if showNewTemplateModal.show}
    <NewTemplate bind:showNewTemplateModal />
{/if}

<section id="left">
    <h4>Presentation</h4>
    <nav>
        <button
            onclick={() => view.setPresentationChild("templates")}
            class={view.view.presentation == "templates"
                ? undefined
                : "nostyle"}
        >
            Templates
        </button>
        <button
            onclick={() => view.setPresentationChild("themes")}
            class={view.view.presentation == "themes" ? undefined : "nostyle"}
        >
            Themes
        </button>
        <button
            onclick={() => view.setPresentationChild("components")}
            class={view.view.presentation == "components"
                ? undefined
                : "nostyle"}
        >
            Components
        </button>
    </nav>

    {#if view.view.presentation == "templates"}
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
            {#each project.project.config?.templates ?? [] as template}
                <li
                    class={template.name == view.view.template
                        ? "selected"
                        : undefined}
                >
                    <button
                        onclick={() => {
                            view.setTemplate(template.name);
                        }}
                        class="nostyle"
                    >
                        {#if MIME_ICONS[template.mime]}
                            {@const Icon = MIME_ICONS[template.mime]}
                            <Icon />
                        {:else}
                            <Brackets />
                        {/if}
                        <span>
                            {template.name}
                        </span>
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    #left {
        width: 250px;
        height: calc(100vh - 66px);
        border-right: 1px solid lightgrey;
        overflow-y: auto;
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

    button.add {
        font-size: 16px;
        padding: 0;
        padding-bottom: 4px;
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
