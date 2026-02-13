<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";

    import {getContext} from "svelte";
    import type {ActionConfig, Project} from "../types";
    import Editor from "../components/Editor.svelte";
    import {build, getFileAsString, install, writeStringToFile,} from "../bridge";
    import Edit from "../components/icons/Edit.svelte";
    import ActionsTree from "../components/trees/Actions.svelte";

    let rightPane: { val: "dependencies" | "build" | "test" } = $state({
        val: "dependencies",
    });

    let code: { editor: ace.Editor | null } = $state({editor: null});
    let dependencies: { editor: ace.Editor | null } = $state({editor: null});

    let view: { view: { action: string | null } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let action: { config: ActionConfig | null } = $derived.by(() => {
        let ac: ActionConfig | null = null;

        project.project.config?.actions?.forEach((action) => {
            if (action.name == view.view.action) {
                ac = action;
            }
        });

        return {config: ac};
    });

    $effect(() => {
        if (code.editor) {
            code.editor.setTheme("ace/theme/monokai");
        }
        if (dependencies.editor) {
            dependencies.editor.setTheme("ace/theme/monokai");
        }

        if (action.config && project.project.path) {
            function setup(value: string, file: string, editor: ace.Editor) {
                editor.removeAllListeners("change");
                editor.setValue(value);

                let debounce: number | null;

                editor.addEventListener("change", () => {
                    if (debounce) clearTimeout(debounce);

                    debounce = window.setTimeout(async () => {
                        if (action.config && project.project.path) {
                            const value = editor.getValue() ?? "";
                            await writeStringToFile(
                                project.project.path,
                                file,
                                value,
                            );

                            await build(project.project.path);

                            await install(
                                project.project.path,
                                action.config.name,
                            );
                        }
                    }, 1000);
                });
            }

            switch (action.config.lang) {
                case "Rust": {
                    if (code.editor) {
                        code.editor.session.setMode("ace/mode/rust");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/src/main.rs`,
                        ).then((mainRs) => {
                            if (code.editor && action.config) {
                                setup(
                                    mainRs,
                                    `${action.config.dir_path}/src/main.rs`,
                                    code.editor,
                                );
                            }
                        });
                    }
                    if (dependencies.editor) {
                        dependencies.editor.session.setMode("ace/mode/toml");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/Cargo.toml`,
                        ).then((cargoToml) => {
                            if (dependencies.editor && action.config) {
                                setup(
                                    cargoToml,
                                    `${action.config.dir_path}/Cargo.toml`,
                                    dependencies.editor,
                                );
                            }
                        });
                    }
                    break;
                }
                case "JavaScript": {
                    if (code.editor) {
                        code.editor.session.setMode("ace/mode/javascript");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/main.js`,
                        ).then((mainJs) => {
                            if (code.editor && action.config) {
                                setup(
                                    mainJs,
                                    `${action.config.dir_path}/main.js`,
                                    code.editor,
                                );
                            }
                        });
                    }
                    if (dependencies.editor) {
                        dependencies.editor.session.setMode("ace/mode/json");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/package.json`,
                        ).then((packageJson) => {
                            if (dependencies.editor && action.config) {
                                setup(
                                    packageJson,
                                    `${action.config.dir_path}/package.json`,
                                    dependencies.editor,
                                );
                            }
                        });
                    }
                }
            }
        }
    });
</script>

<!-- todo: need a "run" button that pops open a form with the "accepts" input form -->

<ActionsTree/>

<section class="center" id="actions-center">
    <section id="action-editor">
        <span>
            <button>
                {#if action.config?.lang === "Rust"}
                    main.rs
                {:else if action.config?.lang === "JavaScript"}
                    main.js
                {/if}
            </button>
        </span>
        <Editor bind:editor={code.editor}/>
    </section>

    {#if rightPane.val === "dependencies"}
        <section id="action-dependencies">
            <span>
                <button>Dependencies</button>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "build")}
                >
                    Build
                </button>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "test")}
                >
                    Test
                </button>
            </span>
            <Editor bind:editor={dependencies.editor}/>
        </section>
    {:else if rightPane.val === "build"}
        <section id="action-build">
            <span>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "dependencies")}
                >
                    Dependencies
                </button>
                <button>Build</button>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "test")}
                >
                    Test
                </button>
            </span>
        </section>
    {:else if rightPane.val === "test"}
        <section id="action-test">
            <span>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "dependencies")}
                >
                    Dependencies
                </button>
                <button
                        class="nostyle"
                        onclick={() => (rightPane.val = "build")}
                >
                    Build
                </button>
                <button>Test</button>
            </span>
        </section>
    {/if}
</section>

<section class="right" id="action-config">
    <div class="right-header">
        <h5>Config</h5>
        <button>
            <Edit/>
        </button>
    </div>
    <div class="config-item">
        <strong>Language</strong>
        <span>{action.config?.lang}</span>
    </div>
    <div class="config-item">
        <strong>Directory</strong>
        <span>{action.config?.dir_path}</span>
    </div>
    <div class="config-item">
        <strong>Access</strong>
    </div>
    {#each action.config?.access ?? [] as access, i (i)}
        {#if access.Action}
            <div class="config-item">
                <strong>Action</strong>
                <span>{access.Action.name}</span>
            </div>
        {:else if access.Auth}
            <div class="config-item">
                <strong>Auth</strong>
            </div>
            {#each access.Auth.ops as op, i (i)}
                <div class="config-item">
                    <strong>operation</strong>
                    <span>{op}</span>
                </div>
            {/each}
        {:else if access.Content}
            <div class="config-item">
                <strong>Content</strong>
                <span>{access.Content.name}</span>
            </div>
        {:else if access.Model}
            <div class="config-item">
                <strong>Model</strong>
            </div>
            {#each access.Model.ops as op, i (i)}
                <div class="config-item">
                    <strong>operation</strong>
                    <span>{op}</span>
                </div>
            {/each}
        {:else if access.Integration}
            <div class="config-item">
                <strong>Integration</strong>
                <span>{access.Integration.name}</span>
            </div>
        {/if}
    {/each}

    <div class="config-item">
        <strong>Protected</strong>
        <span>{action.config?.protected}</span>
    </div>
</section>

<style>
    .center {
        width: calc(100vw - 522px);
        height: calc(100vh - 41px);
    }

    #actions-center {
        display: flex;
        overflow: hidden;
    }

    #action-editor,
    #action-build,
    #action-test,
    #action-dependencies {
        width: 50%;
        height: 100%;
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
        border-bottom: 1px solid lightgrey;
    }

    .config-item {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 10px 16px 10px 4px;
        font-size: 12px;
    }
</style>
