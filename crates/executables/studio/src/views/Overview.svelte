<script lang="ts">
    import {
        SvelteFlow,
        type Edge,
        type Node,
        Controls,
        MiniMap,
        Position,
    } from "@xyflow/svelte";
    import "@xyflow/svelte/dist/style.css";

    import { getContext, onMount } from "svelte";
    import type {
        ActionConfig,
        ContentDefinition,
        IntegrationConfig,
        LogFields,
        ModelConfig,
        Project,
        TemplateConfig,
    } from "../types";

    import dagre from "@dagrejs/dagre";

    import ActionNode from "../components/nodes/ActionNode.svelte";
    import ModelNode from "../components/nodes/ModelNode.svelte";
    import TemplateNode from "../components/nodes/TemplateNode.svelte";
    import ContentNode from "../components/nodes/ContentNode.svelte";
    import AuthNode from "../components/nodes/AuthNode.svelte";
    import AgentNode from "../components/nodes/AgentNode.svelte";
    import IntegrationNode from "../components/nodes/Integration.svelte";
    import { getAdminLogs } from "../bridge";
    import Close from "../components/icons/Close.svelte";
    import Tune from "../components/icons/Tune.svelte";

    let project: { project: Project } = getContext("project");

    let logs = $state([] as any[]);

    let showLogs = $state(true);

    function getHuman(obj: LogFields): string {
        const keys = Object.keys(obj);

        return (
            keys.reduce((acc, curr, i) => {
                const isLast = i == keys.length - 1;

                return `${acc}${curr}=${obj[curr]}${isLast ? "" : ", "}`;
            }, "{") + "}"
        );
    }

    onMount(async () => {
        if (project.project.path) {
            const now = new Date();

            const to = now.toISOString();
            now.setHours(now.getHours() - 1);
            const from = now.toISOString();

            logs = (await getAdminLogs(project.project.path, from, to)).map(
                (logLine) => {
                    const { fields, span, spans } = logLine;

                    const humanFields = "fields=" + getHuman(fields);
                    const humanSpan = "span=" + getHuman(span);
                    const humanSpans =
                        "spans=[" +
                        spans.reduce((acc, curr, i) => {
                            const isLast = i == spans.length - 1;

                            return `${acc}${getHuman(curr)}${isLast ? "" : ", "}`;
                        }, "") +
                        "]";

                    return {
                        ...logLine,
                        human: `${humanFields} ${humanSpan} ${humanSpans}`,
                    };
                },
            );
        }
    });

    const dagreGraph = new dagre.graphlib.Graph();
    dagreGraph.setDefaultEdgeLabel(() => ({}));

    const defaultNodeWidth = 240;
    const defaultNodeHeight = 90;

    const modelNodeHeight = 230;

    // copied from: https://svelteflow.dev/examples/layout/dagre
    function getLayoutedElements(
        nodes: Node[],
        edges: Edge[],
        direction = "LR",
    ) {
        const isHorizontal = direction === "LR";
        dagreGraph.setGraph({ rankdir: direction });

        nodes.forEach((node) => {
            if (node.type == "model") {
                dagreGraph.setNode(node.id, {
                    width: defaultNodeWidth,
                    height: modelNodeHeight,
                });
            } else {
                dagreGraph.setNode(node.id, {
                    width: defaultNodeWidth,
                    height: defaultNodeHeight,
                });
            }
        });

        edges.forEach((edge) => {
            dagreGraph.setEdge(edge.source, edge.target);
        });

        dagre.layout(dagreGraph);

        const layoutedNodes = nodes.map((node) => {
            const nodeWithPosition = dagreGraph.node(node.id);
            node.targetPosition = isHorizontal ? Position.Left : Position.Top;
            node.sourcePosition = isHorizontal
                ? Position.Right
                : Position.Bottom;

            // We are shifting the dagre node position (anchor=center center) to the top left
            // so it matches the React Flow node anchor point (top left).

            if (node.type == "model") {
                return {
                    ...node,
                    position: {
                        x: nodeWithPosition.x - defaultNodeWidth / 2,
                        y: nodeWithPosition.y - modelNodeHeight / 2,
                    },
                };
            } else {
                return {
                    ...node,
                    position: {
                        x: nodeWithPosition.x - defaultNodeWidth / 2,
                        y: nodeWithPosition.y - defaultNodeHeight / 2,
                    },
                };
            }
        });

        return { nodes: layoutedNodes, edges };
    }

    let [nodes, edges] = $derived.by(() => {
        let nodes: Node[] = [];
        let edges: Edge[] = [];

        nodes.push({
            id: `agent-browser`,
            position: { x: 0, y: 0 },
            type: "agent",
            data: { label: "Browser" },
        });

        const contentByName: { [key: string]: ContentDefinition } = {};
        const modelByName: { [key: string]: ModelConfig } = {};
        const integrationByName: { [key: string]: IntegrationConfig } = {};
        const actionByName: { [key: string]: ActionConfig } = {};
        const templateByName: { [key: string]: TemplateConfig } = {};

        project.project.config?.content?.definitions.forEach((content) => {
            nodes.push({
                id: `content-${content.idx}`,
                position: { x: 0, y: 0 },
                type: "content",
                data: { definition: content },
            });

            contentByName[content.name] = content;
        });

        project.project.config?.models?.forEach((model) => {
            nodes.push({
                id: `model-${model.idx}`,
                position: { x: 0, y: 0 },
                type: "model",
                data: { config: model },
            });

            modelByName[model.name] = model;
        });

        project.project.config?.integrations?.forEach((integration) => {
            nodes.push({
                id: `integration-${integration.idx}`,
                position: { x: 0, y: 0 },
                type: "integration",
                data: { config: integration },
            });

            integrationByName[integration.name] = integration;
        });

        const edgeMap: Record<string, Edge> = {};

        project.project.config?.models?.forEach((model) => {
            model.fields.forEach((field) => {
                if (typeof field.kind != "string") {
                    if (field.kind.Ref) {
                        const refModel = modelByName[field.kind.Ref.model];

                        let sourceIdx: number;
                        let targetIdx: number;

                        if (model.idx < refModel.idx) {
                            sourceIdx = model.idx;
                            targetIdx = refModel.idx;
                        } else {
                            sourceIdx = refModel.idx;
                            targetIdx = model.idx;
                        }

                        const edgeId = `model-${sourceIdx}-model-${targetIdx}`;

                        if (edgeMap[edgeId]) {
                            if (refModel.idx == sourceIdx) {
                                edgeMap[edgeId].label = `${
                                    field.kind.Ref.many ? "many" : "one"
                                } ${edgeMap[edgeId].label}`;
                            } else {
                                edgeMap[edgeId].label += field.kind.Ref.many
                                    ? "many"
                                    : "one";
                            }
                        } else {
                            edgeMap[edgeId] = {
                                id: edgeId,
                                source: `model-${sourceIdx}`,
                                target: `model-${targetIdx}`,
                                animated: false,
                                targetHandle: "Reference",
                                sourceHandle: "Reference",
                                label:
                                    refModel.idx == sourceIdx
                                        ? `${field.kind.Ref.many ? "many" : "one"} to `
                                        : ` to ${field.kind.Ref.many ? "many" : "one"}`,
                            };
                        }
                    }
                }
            });

            Object.entries(edgeMap).forEach(([_, edge]) => {
                edges.push(edge);
            });
        });

        project.project.config?.actions?.forEach((action) => {
            nodes.push({
                id: `action-${action.idx}`,
                position: { x: 0, y: 0 },
                type: "action",
                data: { config: action },
            });

            action.access.forEach((access) => {
                if (access.Model) {
                    const model = modelByName[access.Model.name];

                    access.Model.ops.forEach((op) => {
                        edges.push({
                            id: `action-${action.idx}-model-${model.idx}`,
                            source: `action-${action.idx}`,
                            target: `model-${model.idx}`,
                            animated: true,
                            targetHandle: op,
                        });
                    });
                } else if (access.Auth) {
                    access.Auth.ops.forEach((op) => {
                        if (op == "SetTokenFields") {
                            edges.push({
                                id: `action-${action.idx}-auth-set-token-fields`,
                                source: `action-${action.idx}`,
                                target: `auth-set-token-fields`,
                                animated: true,
                            });
                        }
                    });
                } else if (access.Content) {
                    const content = contentByName[access.Content.name];

                    edges.push({
                        id: `action-${action.idx}-content-${content.idx}`,
                        source: `action-${action.idx}`,
                        target: `content-${content.idx}`,
                        animated: true,
                    });
                } else if (access.Integration) {
                    const integration =
                        integrationByName[access.Integration.name];

                    edges.push({
                        id: `action-${action.idx}-integration-${integration.idx}`,
                        source: `action-${action.idx}`,
                        target: `integration-${integration.idx}`,
                        animated: true,
                    });
                }
            });

            action.triggered_by.forEach((trigger) => {
                if (trigger == "Registration") {
                    edges.push({
                        id: `action-${action.idx}-auth-register`,
                        target: `action-${action.idx}`,
                        source: `auth-register`,
                        animated: true,
                    });
                } else if (typeof trigger != "string" && trigger.Content) {
                    const content = contentByName[trigger.Content.name];

                    edges.push({
                        id: `action-${action.idx}-content-${content.idx}`,
                        source: `content-${content.idx}`,
                        target: `action-${action.idx}`,
                        animated: true,
                    });
                }
            });

            actionByName[action.name] = action;
        });

        project.project.config?.templates?.forEach((template) => {
            nodes.push({
                id: `template-${template.idx}`,
                position: { x: 0, y: 0 },
                type: "template",
                data: { config: template },
            });

            edges.push({
                id: `template-${template.idx}-agent-browser`,
                target: `template-${template.idx}`,
                source: `agent-browser`,
                animated: true,
            });

            template.models?.forEach((ref) => {
                const model = modelByName[ref.name];

                edges.push({
                    id: `template-${template.idx}-model-${model.idx}`,
                    source: `template-${template.idx}`,
                    target: `model-${model.idx}`,
                    animated: true,
                    // todo: check whether this is Get/Query/Search
                    targetHandle: "Query",
                });
            });

            template.content?.forEach((ref) => {
                const content = contentByName[ref.name];

                edges.push({
                    id: `template-${template.idx}-content-${content.idx}`,
                    source: `template-${template.idx}`,
                    target: `content-${content.idx}`,
                    animated: true,
                });
            });

            template.actions?.forEach((actionName) => {
                if (actionName == "register" || actionName == "login") {
                    edges.push({
                        id: `template-${template.idx}-auth-${actionName}`,
                        source: `template-${template.idx}`,
                        target: `auth-${actionName}`,
                        animated: true,
                    });
                } else {
                    const action = actionByName[actionName];

                    edges.push({
                        id: `template-${template.idx}-action-${action.idx}`,
                        source: `template-${template.idx}`,
                        target: `action-${action.idx}`,
                        animated: true,
                    });
                }
            });

            templateByName[template.name] = template;
        });

        if (project.project.config?.auth) {
            nodes.push({
                id: `auth-register`,
                position: { x: 0, y: 0 },
                type: "auth",
                data: {
                    config: project.project.config.auth,
                    action: "register",
                },
            });

            nodes.push({
                id: `auth-login`,
                position: { x: 0, y: 0 },
                type: "auth",
                data: { config: project.project.config.auth, action: "login" },
            });

            nodes.push({
                id: `auth-set-token-fields`,
                position: { x: 0, y: 0 },
                type: "auth",
                data: {
                    config: project.project.config.auth,
                    action: "set-token-fields",
                },
            });

            const totpTemplate =
                templateByName[
                    project.project.config.auth.mfa.totp.template ?? ""
                ];

            if (totpTemplate) {
                edges.push({
                    id: `auth-totp-template-${totpTemplate.idx}`,
                    target: `template-${totpTemplate.idx}`,
                    source: `auth-register`,
                    animated: true,
                });
            }
        }

        const { nodes: layoutedNodes, edges: layoutedEdges } =
            getLayoutedElements(nodes, edges);

        return [layoutedNodes, layoutedEdges];
    });

    const nodeTypes = {
        agent: AgentNode,
        action: ActionNode,
        model: ModelNode,
        integration: IntegrationNode,
        template: TemplateNode,
        content: ContentNode,
        auth: AuthNode,
    };
</script>

<!-- ?? need a checklist in upper left, to select which components to display in the graph. -->

<section>
    <!-- !! this is where we integrate logging -->
    <!-- ** use logs to augment the graph display, and show logs for a given component when selected -->
    <div style:width="100%" style:height="100%">
        <SvelteFlow bind:nodes {nodeTypes} bind:edges fitView>
            <MiniMap nodeStrokeWidth={3} />
            <Controls />
        </SvelteFlow>
    </div>
</section>

<button
    id="logs-toggle"
    style="right: {showLogs ? 'calc(40vw - 2px)' : '0'};"
    onclick={() => (showLogs = !showLogs)}
>
    {#if showLogs}
        <Close />
    {:else}
        <Tune />
    {/if}
</button>

{#if showLogs}
    <section id="logs">
        {#each logs as logLine}
            <div>
                {#if logLine.level == "TRACE"}
                    <span class="trace-lvl">{logLine.level}</span>
                {:else if logLine.level == "DEBUG"}
                    <span class="debug-lvl">{logLine.level}</span>
                {:else if logLine.level == "INFO"}
                    <span class="info-lvl">{logLine.level}</span>
                {:else if logLine.level == "WARN"}
                    <span class="warn-lvl">{logLine.level}</span>
                {:else if logLine.level == "ERROR"}
                    <span class="error-lvl">{logLine.level}</span>
                {/if}
                <span>{logLine.timestamp}</span>
                <span>{logLine.message}</span>
                <span>{logLine.human}</span>
            </div>
        {/each}
    </section>
{/if}

<style>
    section {
        width: 100vw;
        height: calc(100vh - 66px);
    }

    #logs-toggle {
        position: fixed;
        height: fit-content;
        width: fit-content;
        border-bottom-right-radius: 0;
        border-top-right-radius: 0;
    }

    #logs {
        position: fixed;
        right: 0;
        top: 66px;
        height: calc(100vh - 66px);
        width: 40vw;
        background-color: black;
        color: white;
        overflow-y: auto;
        overflow-x: auto;
    }

    #logs > div {
        white-space: nowrap;
        font-family: monospace;
        padding: 2px 8px;
    }

    .trace-lvl {
        color: indigo;
    }

    .debug-lvl {
        color: blue;
    }

    .info-lvl {
        color: green;
    }

    .warn-lvl {
        color: yellow;
    }

    .error-lvl {
        color: red;
    }
</style>
