<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";

    import { getContext } from "svelte";
    import type { ActionConfig, Project } from "../types";
    import Editor from "../components/Editor.svelte";
    import { getFileAsString } from "../bridge";
    import Edit from "../components/icons/Edit.svelte";

    let rightPane: { val: "dependencies" | "build" | "test" } = $state({
        val: "dependencies",
    });

    let code: { editor: ace.Editor | null } = $state({ editor: null });
    let dependencies: { editor: ace.Editor | null } = $state({ editor: null });

    let view: { view: { action: string | null } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let action: { config: ActionConfig | null } = $derived.by(() => {
        let ac: ActionConfig | null = null;

        project.project.config?.actions?.forEach((action) => {
            if (action.name == view.view.action) {
                ac = action;
            }
        });

        return { config: ac };
    });

    $effect(() => {
        if (code.editor) {
            code.editor.setTheme("ace/theme/monokai");
        }
        if (dependencies.editor) {
            dependencies.editor.setTheme("ace/theme/monokai");
        }

        if (action.config && project.project.path) {
            switch (action.config.lang) {
                case "Rust": {
                    if (code.editor) {
                        code.editor.session.setMode("ace/mode/rust");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/src/main.rs`,
                        ).then((mainRs) => {
                            code.editor?.removeAllListeners("change");
                            code.editor?.setValue(mainRs);
                        });
                    }
                    if (dependencies.editor) {
                        dependencies.editor.session.setMode("ace/mode/toml");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/Cargo.toml`,
                        ).then((cargoToml) => {
                            dependencies.editor?.removeAllListeners("change");
                            dependencies.editor?.setValue(cargoToml);
                        });
                    }
                    break;
                }
                case "JavaScript": {
                    if (code.editor) {
                        code.editor.session.setMode("ace/mode/javascript");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/index.js`,
                        ).then((mainRs) => {
                            code.editor?.removeAllListeners("change");
                            code.editor?.setValue(mainRs);
                        });
                    }
                    if (dependencies.editor) {
                        dependencies.editor.session.setMode("ace/mode/json");

                        getFileAsString(
                            project.project.path,
                            `${action.config.dir_path}/package.json`,
                        ).then((cargoToml) => {
                            dependencies.editor?.removeAllListeners("change");
                            dependencies.editor?.setValue(cargoToml);
                        });
                    }
                }
            }
        }
    });
</script>

<section id="actions-center" class="center">
    <section id="action-editor">
        <span>
            <button>
                {#if action.config?.lang == "Rust"}
                    main.rs
                {:else if action.config?.lang == "JavaScript"}
                    index.js
                {/if}
            </button>
        </span>
        <Editor bind:editor={code.editor} />
    </section>

    {#if rightPane.val == "dependencies"}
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
            <Editor bind:editor={dependencies.editor} />
        </section>
    {:else if rightPane.val == "build"}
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
    {:else if rightPane.val == "test"}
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

<section id="action-config" class="right">
    <div class="right-header">
        <h5>Config</h5>
        <button><Edit /></button>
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
    {#each action.config?.access ?? [] as access}
        {#if access.Action}
            <div class="config-item">
                <strong>Action</strong>
                <span>{access.Action.name}</span>
            </div>
        {:else if access.Auth}
            <div class="config-item">
                <strong>Auth</strong>
            </div>
            {#each access.Auth.ops as op}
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
            {#each access.Model.ops as op}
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
        <span>{action.config?.protected ? true : false}</span>
    </div>
</section>

<style>
    .center {
        width: calc(100vw - 475px);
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
