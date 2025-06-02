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

    import { getContext } from "svelte";
    import type { ContentDefinition, ModelConfig, Project } from "../types";

    import dagre from "@dagrejs/dagre";

    import ActionNode from "../components/nodes/ActionNode.svelte";
    import ModelNode from "../components/nodes/ModelNode.svelte";
    import TemplateNode from "../components/nodes/TemplateNode.svelte";
    import ContentNode from "../components/nodes/ContentNode.svelte";

    const dagreGraph = new dagre.graphlib.Graph();
    dagreGraph.setDefaultEdgeLabel(() => ({}));

    const nodeWidth = 172;
    const nodeHeight = 36;

    // copied from: https://svelteflow.dev/examples/layout/dagre
    function getLayoutedElements(
        nodes: Node[],
        edges: Edge[],
        direction = "LR",
    ) {
        const isHorizontal = direction === "LR";
        dagreGraph.setGraph({ rankdir: direction });

        nodes.forEach((node) => {
            dagreGraph.setNode(node.id, {
                width: nodeWidth,
                height: nodeHeight,
            });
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
            return {
                ...node,
                position: {
                    x: nodeWithPosition.x - nodeWidth / 2,
                    y: nodeWithPosition.y - nodeHeight / 2,
                },
            };
        });

        return { nodes: layoutedNodes, edges };
    }

    let {
        project: { config },
    }: { project: Project } = getContext("project");

    let [nodes, edges] = $derived.by(() => {
        let nodes: Node[] = [];
        let edges: Edge[] = [];

        const contentByName: { [key: string]: ContentDefinition } = {};
        const modelByName: { [key: string]: ModelConfig } = {};

        config?.content?.definitions.forEach((content) => {
            nodes.push({
                id: `content-${content.idx}`,
                position: { x: 0, y: 0 },
                type: "content",
                data: { definition: content },
            });

            contentByName[content.name] = content;
        });

        config?.models?.forEach((model) => {
            nodes.push({
                id: `model-${model.idx}`,
                position: { x: 0, y: 0 },
                type: "model",
                data: { config: model },
            });

            modelByName[model.name] = model;
        });

        config?.actions?.forEach((action) => {
            nodes.push({
                id: `action-${action.idx}`,
                position: { x: 0, y: 0 },
                type: "action",
                data: { config: action },
            });

            action.access.forEach((access) => {
                if (access.Model) {
                    const model = modelByName[access.Model.name];

                    edges.push({
                        id: `action-${action.idx}-model-${model.idx}`,
                        source: `action-${action.idx}`,
                        target: `model-${model.idx}`,
                        animated: true,
                    });
                }
            });
        });

        config?.templates?.forEach((template) => {
            nodes.push({
                id: `template-${template.idx}`,
                position: { x: 0, y: 0 },
                type: "template",
                data: { config: template },
            });

            template.models?.forEach((ref) => {
                const model = modelByName[ref.name];

                edges.push({
                    id: `template-${template.idx}-model-${model.idx}`,
                    target: `template-${template.idx}`,
                    source: `model-${model.idx}`,
                    animated: true,
                });
            });

            template.content?.forEach((ref) => {
                const content = contentByName[ref.name];

                edges.push({
                    id: `template-${template.idx}-content-${content.idx}`,
                    target: `template-${template.idx}`,
                    source: `content-${content.idx}`,
                    animated: true,
                });
            });
        });

        const { nodes: layoutedNodes, edges: layoutedEdges } =
            getLayoutedElements(nodes, edges);

        return [layoutedNodes, layoutedEdges];
    });

    const nodeTypes = {
        action: ActionNode,
        model: ModelNode,
        template: TemplateNode,
        content: ContentNode,
    };
</script>

<section class="center">
    <div style:width="100%" style:height="100%">
        <SvelteFlow bind:nodes {nodeTypes} bind:edges fitView>
            <MiniMap nodeStrokeWidth={3} />
            <Controls />
        </SvelteFlow>
    </div>
</section>
