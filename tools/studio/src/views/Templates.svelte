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

    import iframeResize from "@iframe-resizer/parent";

    let editorElement: HTMLElement;
    let editor: ace.Editor;

    let desktopIframe: HTMLIFrameElement;
    let tabletIframe: HTMLIFrameElement;
    let mobileIframe: HTMLIFrameElement;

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

    onMount(() => {
        editor = ace.edit(editorElement);
        editor.setTheme("ace/theme/monokai");

        const options: any = {
            license: "GPLv3",
            log: "collapsed",
            waitForLoad: true,
            checkOrigin: [`http://localhost:${project.project.port}`],
        };

        iframeResize(options, desktopIframe);
        iframeResize(options, tabletIframe);
        iframeResize(options, mobileIframe);
    });

    $effect(() => {
        if (template.config && project.project.path) {
            desktopIframe.src = `http://localhost:${project.project.port}${template.config.route}`;
            tabletIframe.src = `http://localhost:${project.project.port}${template.config.route}`;
            mobileIframe.src = `http://localhost:${project.project.port}${template.config.route}`;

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

                                desktopIframe.src = desktopIframe.src;
                                tabletIframe.src = tabletIframe.src;
                                mobileIframe.src = mobileIframe.src;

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
        <div id="desktop-wrapper">
            <div><strong><Desktop /> Desktop</strong></div>
            <iframe
                id="desktop"
                title="preview"
                bind:this={desktopIframe}
                frameborder="0"
                style="border-style: none; border-width: 0px;"
            >
            </iframe>
        </div>
        <div id="tablet-wrapper">
            <div><strong><Tablet /> Tablet</strong></div>
            <iframe
                id="tablet"
                title="preview"
                bind:this={tabletIframe}
                frameborder="0"
                style="border-style: none; border-width: 0px;"
            >
            </iframe>
        </div>
        <div id="mobile-wrapper">
            <div><strong><Mobile /> Mobile</strong></div>
            <iframe
                id="mobile"
                title="preview"
                bind:this={mobileIframe}
                frameborder="0"
                style="border-style: none; border-width: 0px;"
            >
            </iframe>
        </div>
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

    #template-editor {
        width: 50%;
        height: 100%;
    }

    #template-preview {
        overflow-y: scroll;
        overflow-x: scroll;

        background-color: black;
        padding: 150px 100px;
        height: calc(100% - 300px);
        width: calc(50% - 200px);
        display: flex;
    }

    #desktop-wrapper {
        margin-right: -500px;
    }

    #desktop-wrapper > div {
        width: calc((1200px / 2) - 20px);
    }

    #tablet-wrapper {
        margin-right: -305px;
    }

    #tablet-wrapper > div {
        width: calc((810px / 2) - 20px);
    }

    #mobile-wrapper > div {
        width: calc((375px / 2) - 20px);
    }

    #template-preview > div > div {
        padding: 8px 10px;
        background-color: white;
        border-radius: 10px;
    }

    #template-preview > div > div > strong {
        display: flex;
        align-items: center;
        gap: 8px;
    }

    iframe#desktop {
        width: 1200px;
    }

    iframe#tablet {
        width: 810px;
    }
    iframe#mobile {
        width: 375px;
    }

    iframe {
        margin-top: 14px;
        background-color: white;
        transform: scale(0.5);
        transform-origin: 0 0;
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
