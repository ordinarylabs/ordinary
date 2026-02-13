<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import {type Component, getContext} from "svelte";
    import type {ParentView} from "../types";

    import Terminal from "./icons/Terminal.svelte";
    import Content from "./icons/Content.svelte";
    import Identity from "./icons/Identity.svelte";
    import Settings from "./icons/Settings.svelte";
    import Stats from "./icons/Stats.svelte";
    import StatsSolid from "./icons/StatsSolid.svelte";
    import Models from "./icons/Models.svelte";
    import Servers from "./icons/Servers.svelte";
    import Browser from "./icons/Browser.svelte";
    import Integrations from "./icons/Integrations.svelte";
    import Assets from "./icons/Assets.svelte";
    import Projects from "./icons/Projects.svelte";
    import ContentSolid from "./icons/ContentSolid.svelte";
    import AssetsSolid from "./icons/AssetsSolid.svelte";
    import BrowserSolid from "./icons/BrowserSolid.svelte";
    import ModelsSolid from "./icons/ModelsSolid.svelte";
    import TerminalSolid from "./icons/TerminalSolid.svelte";
    import IdentitySolid from "./icons/IdentitySolid.svelte";
    import SettingsSolid from "./icons/SettingsSolid.svelte";
    import ProjectsSolid from "./icons/ProjectsSolid.svelte";
    import ServersSolid from "./icons/ServersSolid.svelte";
    import Preferences from "./icons/Preferences.svelte";
    import PreferencesSolid from "./icons/PreferencesSolid.svelte";

    const view: {
        view: { parent: ParentView };
        setParent(params: ParentView): void;
    } = getContext("view");

    const AGGREGATE_TABS: [ParentView, string, Component, Component][] = [
        ["insights", "Insights", Stats, StatsSolid],
    ];

    const APP_TABS: [ParentView, string, Component, Component][] = [
        ["content", "Content", Content, ContentSolid],
        ["assets", "Assets", Assets, AssetsSolid],
        ["presentation", "Presentation", Browser, BrowserSolid],
        ["models", "Models", Models, ModelsSolid],
        ["actions", "Actions", Terminal, TerminalSolid],
        ["integrations", "Integrations", Integrations, Integrations],
        ["identity", "Identity", Identity, IdentitySolid],
        ["settings", "Settings", Settings, SettingsSolid],
    ];

    const ADMIN_TABS: [ParentView, string, Component, Component][] = [
        ["servers", "Servers", Servers, ServersSolid],
        ["projects", "Projects", Projects, ProjectsSolid],
    ];

    const CONSOLE_TABS: [ParentView, string, Component, Component][] = [
        ["preferences", "Preferences", Preferences, PreferencesSolid],
    ];
</script>

<nav>
    <div>
        {#each AGGREGATE_TABS as [viewName, label, Icon, Selected] (viewName)}
            <button
                    onclick={() => view.setParent(viewName)}
                    class={[
                    view.view.parent === viewName ? "left-border" : "nostyle",
                    "icon",
                ]}
                    aria-label={label}
                    title={label}
            >
                {#if view.view.parent === viewName}
                    <Selected/>
                {:else}
                    <Icon/>
                {/if}
            </button>
        {/each}

        <hr/>

        {#each APP_TABS as [viewName, label, Icon, Selected] (viewName)}
            <button
                    onclick={() => view.setParent(viewName)}
                    class={[
                    view.view.parent === viewName ? "left-border" : "nostyle",
                    "icon",
                ]}
                    aria-label={label}
                    title={label}
            >
                {#if view.view.parent === viewName}
                    <Selected/>
                {:else}
                    <Icon/>
                {/if}
            </button>
        {/each}

        <hr/>

        {#each ADMIN_TABS as [viewName, label, Icon, Selected] (viewName)}
            <button
                    onclick={() => view.setParent(viewName)}
                    class={[
                    view.view.parent === viewName ? "left-border" : "nostyle",
                    "icon",
                ]}
                    aria-label={label}
                    title={label}
            >
                {#if view.view.parent === viewName}
                    <Selected/>
                {:else}
                    <Icon/>
                {/if}
            </button>
        {/each}
    </div>

    <div class="console-tabs">
        {#each CONSOLE_TABS as [viewName, label, Icon, Selected] (viewName)}
            <button
                    onclick={() => view.setParent(viewName)}
                    class={[
                    view.view.parent === viewName ? "left-border" : "nostyle",
                    "icon",
                ]}
                    aria-label={label}
                    title={label}
            >
                {#if view.view.parent === viewName}
                    <Selected/>
                {:else}
                    <Icon/>
                {/if}
            </button>
        {/each}
    </div>
</nav>

<style>
    nav,
    nav > div {
        background-color: white;

        display: flex;
        align-items: center;
        flex-direction: column;
    }

    nav {
        padding: 6px 0;
        border-right: solid 1px lightgrey;
        height: calc(100vh - 41px);
        justify-content: space-between;
    }

    nav > div {
        justify-content: flex-start;
    }

    button {
        margin: 3px 0;
    }

    hr {
        width: 75%;
        color: whitesmoke;
    }

    .console-tabs {
        justify-content: flex-end;
        padding: 11px 0;
    }
</style>
