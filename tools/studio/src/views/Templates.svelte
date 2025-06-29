<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";
    import { getContext, onMount } from "svelte";
    import type { ParentView, Project, TemplateConfig } from "../types";
    import {
        build,
        getFileAsString,
        upload,
        writeStringToFile,
    } from "../bridge";

    let editorElement: HTMLElement;
    let iframeElement: HTMLIFrameElement;
    let editor: ace.Editor;

    onMount(() => {
        editor = ace.edit(editorElement);
        editor.setTheme("ace/theme/monokai");
    });

    let view: { view: { template: string | null } } = getContext("view");
    let project: { project: Project } = getContext("project");

    let template: { config: TemplateConfig | null } = $derived.by(() => {
        let tc: TemplateConfig | null = null;

        project.project.config?.templates?.forEach((template) => {
            if (template.name == view.view.template) {
                tc = template;
            }
        });

        return { config: tc };
    });

    $effect(() => {
        console.log(template.config?.name);

        if (template.config && project.project.path) {
            const ext = template.config.path.split(".").at(-1);

            switch (ext) {
                case "html": {
                    editor.session.setMode("ace/mode/html");
                }
            }

            iframeElement.src = `http://localhost:${project.project.port}${template.config.route}`;

            getFileAsString(project.project.path, template.config.path).then(
                (templateFile) => {
                    editor.removeAllListeners("change");
                    editor.setValue(templateFile);

                    let templateDebounce: number | null;

                    editor.addEventListener("change", () => {
                        if (templateDebounce) clearTimeout(templateDebounce);

                        templateDebounce = setTimeout(async () => {
                            if (template.config && project.project.path) {
                                const value = editor.getValue();
                                await writeStringToFile(
                                    project.project.path,
                                    template.config.path,
                                    value,
                                );

                                await build(project.project.path);
                                await upload(
                                    project.project.path,
                                    template.config.name,
                                );

                                iframeElement.src = iframeElement.src;

                                templateDebounce = null;
                            }
                        }, 500);
                    });
                },
            );
        }
    });
</script>

<section id="templates-center" class="center">
    <section id="template-editor" bind:this={editorElement}></section>
    <section id="template-preview">
        <iframe title="preview" bind:this={iframeElement}></iframe>
    </section>
</section>

<section id="templates-right" class="right">
    <div class="right-header">
        <!--  -->
    </div>
    <section id="template-config">
        <!-- should display the number of bytes transferred, and other locally attainable page speed insights. -->
        <!-- it should be obvious _as you develop_ what the impact is going to be on your user. -->
        <form id="template-config-form">
            <label>
                Name
                <input type="text" id="template-name" />
            </label>
            <label>
                Route
                <input type="text" id="template-route" />
            </label>
            <label>
                Cache
                <select name="cache" id="template-cache">
                    <option value="Never">Never</option>
                    <option value="Static">Static</option>
                    <option value="Computed">Computed</option>
                </select>
            </label>
            <label>
                Path
                <input disabled type="text" id="template-path" />
            </label>
            <label>
                MIME
                <select name="mime" id="template-mime">
                    <option value="application/json">application/json</option>
                    <option value="image/svg+xml">image/svg+xml</option>
                    <option value="text/css">text/css</option>
                    <option value="text/csv">text/csv</option>
                    <option value="text/html">text/html</option>
                    <option value="text/javascript">text/javascript</option>
                    <option value="text/plain">text/plain</option>
                    <option value="text/xml">text/xml</option>
                </select>
            </label>
            <input disabled type="submit" value="Save" />
        </form>
    </section>
    <details>
        <summary>Styles</summary>
        <section id="template-styles"></section>
    </details>
    <details>
        <summary>Fields</summary>
        <section id="template-fields">
            <form id="fixed-fields">
                <div class="name-value">
                    <input class="name" type="text" value="asdf" />
                    <input class="value" type="text" value="asdf" />
                </div>
            </form>
        </section>
    </details>
    <details>
        <summary>Content</summary>
        <section id="template-content"></section>
    </details>
    <details>
        <summary>Models</summary>
        <section id="template-models">
            <form id="model-fields">
                <label>
                    Model
                    <select name="model" id="template-models-select">
                        <option value="user">user</option>
                        <option value="post">post</option>
                    </select>
                </label>
                <label>
                    Fields
                    <label class="checkbox-label"
                        ><input type="checkbox" />username</label
                    >
                    <label class="checkbox-label"
                        ><input type="checkbox" />display_name</label
                    >
                </label>
            </form>
        </section>
    </details>
    <details>
        <summary>Actions</summary>
        <section id="template-actions"></section>
    </details>
    <details>
        <summary>Integrations</summary>
        <section id="template-integrations"></section>
    </details>
</section>

<style>
    #templates-center {
        display: flex;
        overflow: hidden;
    }

    #template-editor,
    #template-preview {
        width: 50%;
        height: 100%;
    }

    iframe {
        height: calc(100% - 0px);
        width: 100%;
        border: none;
        margin: 0;
    }

    .center {
        width: calc(100vw - 475px);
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
</style>
