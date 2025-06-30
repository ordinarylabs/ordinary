<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";

    import { getContext } from "svelte";
    import type { ActionConfig, Project } from "../types";
    import Editor from "../components/Editor.svelte";
    import { getFileAsString } from "../bridge";

    let leftPane: { val: "dependencies" | "output" } = $state({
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
                }
            }
        }
    });
</script>

<section id="actions-center" class="center">
    <section id="action-editor">
        <span>
            <button>main.rs</button>
        </span>
        <Editor bind:editor={code.editor} />
    </section>

    {#if leftPane.val == "dependencies"}
        <section id="action-dependencies">
            <span>
                <button>Dependencies</button>
                <button
                    class="nostyle"
                    onclick={() => (leftPane.val = "output")}>Output</button
                >
            </span>
            <Editor bind:editor={dependencies.editor} />
        </section>
    {:else if leftPane.val == "output"}
        <section id="action-output">
            <span>
                <button
                    class="nostyle"
                    onclick={() => (leftPane.val = "dependencies")}
                    >Dependencies</button
                >
                <button>Output</button>
            </span>
        </section>
    {/if}
</section>

<section id="action-config" class="right">
    <div class="right-header">
        <h5>Config</h5>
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
    #action-output,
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
    }
</style>
