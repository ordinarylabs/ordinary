<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";
    import {getContext, onMount} from "svelte";
    import type {ContentObject, Project, TemplateConfig} from "../../types";
    import {build, getFileAsString, upload, writeStringToFile,} from "../../bridge";
    import Edit from "../../components/icons/Edit.svelte";
    import Mobile from "../../components/icons/Mobile.svelte";
    import Tablet from "../../components/icons/Tablet.svelte";
    import Desktop from "../../components/icons/Desktop.svelte";

    import iframeResize from "@iframe-resizer/parent";
    import Close from "../../components/icons/Close.svelte";
    import Brackets from "../../components/icons/Brackets.svelte";
    import Play from "../../components/icons/Play.svelte";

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

        return {config: tc};
    });

    let objects: { list: ContentObject[] } = $state({list: []});

    onMount(async () => {
        editor = ace.edit(editorElement);
        editor.setTheme("ace/theme/monokai");

        /* eslint-disable-next-line @typescript-eslint/no-explicit-any */
        const options: any = {
            license: "GPLv3",
            log: "collapsed",
            waitForLoad: true,
            checkOrigin: [`http://localhost:${project.project.port}`],
        };

        iframeResize(options, desktopIframe);
        iframeResize(options, tabletIframe);
        iframeResize(options, mobileIframe);

        if (
            project.project.path &&
            project.project.config?.content?.file_path
        ) {
            const contentJson = await getFileAsString(
                project.project.path,
                project.project.config.content.file_path,
            );

            const contentObjs: ContentObject[] = JSON.parse(contentJson);
            objects.list = contentObjs;
        }
    });

    let route = $derived.by(() => {
        if (template.config && project.project.path) {
            let route = template.config.route;

            // find the first content object if the URL segment has pattern matching for content
            template.config.content?.forEach((contentRef) => {
                if (!contentRef.all) {
                    contentRef.fields.forEach((refField) => {
                        if (refField.bind?.Segment) {
                            objects.list.forEach((obj) => {
                                if (obj.instance_of == contentRef.name) {
                                    route = route.replace(
                                        `{${refField.bind?.Segment?.name}}`,
                                        obj.fields.find(
                                            (val) => val.name == refField.name,
                                        )?.value,
                                    );
                                }
                            });
                        }
                    });
                }
            });

            // todo: figure out how we want to do pattern matched routes for models

            return route;
        }
        return null;
    });

    $effect(() => {
        if (template.config && project.project.path) {
            desktopIframe.src = `http://localhost:${project.project.port}${route}`;
            tabletIframe.src = `http://localhost:${project.project.port}${route}`;
            mobileIframe.src = `http://localhost:${project.project.port}${route}`;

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

    let editorIsOpen = $state({open: false});
</script>

<section class="center" id="templates-center">
    <section
            bind:this={editorElement}
            id="template-editor"
            style={editorIsOpen.open ? "width: 50%;" : "width: 0px;"}
    ></section>
    <section
            id="template-preview"
            style={editorIsOpen.open
            ? "width: calc(50% - 200px);"
            : "width: calc(100% - 200px);"}
    >
        <button
                id="close-btn"
                onclick={() => (editorIsOpen.open = !editorIsOpen.open)}
        >
            {#if editorIsOpen.open}
                <Close/>
            {:else}
                <Brackets/>
            {/if}
        </button>
        <div id="desktop-wrapper">
            <div>
                <div>
                    <Desktop/>
                    <span>
                        <strong>Desktop</strong><span>1200</span>
                    </span>
                </div>
                <div>
                    <a
                            href="http://localhost:{project.project.port}{route}"
                            style="height: 16px;"
                            target="_blank"
                            title="View in browser"
                    >
                        <Play/>
                    </a>
                </div>
            </div>
            <iframe
                    bind:this={desktopIframe}
                    frameborder="0"
                    id="desktop"
                    style="border-style: none; border-width: 0px;"
                    title="preview"
            >
            </iframe>
        </div>
        <div id="tablet-wrapper">
            <div>
                <div>
                    <Tablet/>
                    <span>
                        <strong>Tablet</strong><span>810</span>
                    </span>
                </div>
                <div>
                    <a
                            href="http://localhost:{project.project.port}{route}"
                            style="height: 16px;"
                            target="_blank"
                            title="View in browser"
                    >
                        <Play/>
                    </a>
                </div>
            </div>
            <iframe
                    bind:this={tabletIframe}
                    frameborder="0"
                    id="tablet"
                    style="border-style: none; border-width: 0px;"
                    title="preview"
            >
            </iframe>
        </div>
        <div id="mobile-wrapper">
            <div>
                <div>
                    <Mobile/>
                    <span>
                        <strong>Mobile</strong><span>375</span>
                    </span>
                </div>
                <div>
                    <a
                            href="http://localhost:{project.project.port}{route}"
                            style="height: 16px;"
                            target="_blank"
                            title="View in browser"
                    >
                        <Play/>
                    </a>
                </div>
            </div>
            <iframe
                    bind:this={mobileIframe}
                    frameborder="0"
                    id="mobile"
                    style="border-style: none; border-width: 0px;"
                    title="preview"
            >
            </iframe>
        </div>
    </section>
</section>

<section class="right" id="templates-right">
    <div class="right-header">
        <h5>Configuration</h5>
        <button>
            <Edit/>
        </button>
    </div>
    <div class="config-item">
        <strong>Route</strong>
        <span>{template.config?.route}</span>
    </div>
    <div class="config-item">
        <strong>Call Cache</strong>
        <span>{template.config?.cache?.call}</span>
    </div>
    <div class="config-item">
        <strong>HTTP Cache</strong>
        <span>{template.config?.cache?.http}</span>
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
    a {
        color: black;
    }

    #templates-center {
        display: flex;
        overflow: hidden;
    }

    #template-editor {
        height: 100%;
    }

    #close-btn {
        position: relative;
        background-color: white;
        border-color: white;
        color: black;
        top: -150px;
        left: -102px;
        height: fit-content;
        width: fit-content;
        border-bottom-left-radius: 0;
        border-top-left-radius: 0;
    }

    #template-preview {
        overflow-y: scroll;
        overflow-x: scroll;

        background-color: black;
        padding: 150px 100px;
        height: calc(100% - 300px);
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
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    #template-preview > div > div > div {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 12px;
    }

    #template-preview > div > div > div > span > strong {
        margin-right: 6px;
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

    .config-item {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 10px 16px 10px 4px;
        font-size: 12px;
    }
</style>
