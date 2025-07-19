<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";
    import { getContext, onMount } from "svelte";
    import type { Project, TemplateConfig } from "../types";
    import {
        build,
        getFileAsString,
        upload,
        writeStringToFile,
    } from "../bridge";
    import Edit from "../components/icons/Edit.svelte";
    import Mobile from "../components/icons/Mobile.svelte";
    import Tablet from "../components/icons/Tablet.svelte";
    import Desktop from "../components/icons/Desktop.svelte";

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
        if (template.config && project.project.path) {
            const ext = template.config.path.split(".").at(-1);

            switch (ext) {
                case "html": {
                    editor.session.setMode("ace/mode/html");
                    break;
                }
                case "json": {
                    editor.session.setMode("ace/mode/json");
                    break;
                }
                case "xml": {
                    editor.session.setMode("ace/mode/xml");
                    break;
                }
                case "txt": {
                    editor.session.setMode("ace/mode/txt");
                    break;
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
        <div class="preview-header">
            <button>
                <Desktop />
            </button>
            <button class="nostyle">
                <Mobile />
            </button>
            <button class="nostyle">
                <Tablet />
            </button>
        </div>
        <iframe title="preview" bind:this={iframeElement}></iframe>
    </section>
</section>

<section id="templates-right" class="right">
    <div class="right-header">
        <h5>Configuration</h5>
        <button><Edit /></button>
    </div>
    <div class="config-item">
        <strong>Route</strong>
        <span>{template.config?.route}</span>
    </div>
    <div class="config-item">
        <strong>Cache</strong>
        <span>{template.config?.cache}</span>
    </div>
    <div class="config-item">
        <strong>Path</strong>
        <span>{template.config?.path}</span>
    </div>
    <div class="config-item">
        <strong>MIME</strong>
        <span>{template.config?.mime}</span>
    </div>
    <div class="config-item">
        <strong>Minify</strong>
        <span>{template.config?.minify}</span>
    </div>
    <div class="config-item">
        <strong>Fields</strong>
    </div>
    <div class="config-item">
        <strong>Globals</strong>
    </div>
    <div class="config-item">
        <strong>Content</strong>
    </div>
    <div class="config-item">
        <strong>Models</strong>
    </div>
    <div class="config-item">
        <strong>Actions</strong>
    </div>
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

    .preview-header {
        height: 50px;
        display: flex;
        width: 100%;
        align-items: center;
        justify-content: center;
        gap: 30px;
    }

    iframe {
        height: calc(100% - 54px);
        width: calc(100% - 4px);
        border: 2px solid darkgrey;
        margin: 0;
    }

    .center {
        width: calc(100vw - 475px);
        height: calc(100vh - 66px);
    }

    .right {
        width: 225px;
        height: calc(100vh - 66px);
        overflow-y: auto;
        border-left: 1px solid lightgrey;
    }

    .right-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px;
    }

    .config-item {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 10px 16px 10px 4px;
        font-size: 12px;
    }
</style>
