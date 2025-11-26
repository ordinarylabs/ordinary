<script lang="ts">
    import Header from "../components/Header.svelte";

    import {onMount, setContext} from "svelte";

    import {getSetProjPath} from "../state";
    import type {
        ActionLang,
        HostComponent,
        IdentityChildren,
        InsightsChildren,
        ParentView,
        PresentationChildren,
        Project,
    } from "../types";
    import {
        build,
        checkForInstalledComponents,
        deploy,
        getAssetPaths,
        getConfig,
        installAll,
        login,
        update,
        uploadAll,
        writeAll,
    } from "../bridge";

    import Projects from "../views/Projects.svelte";
    import Actions from "../views/Actions.svelte";
    import Assets from "../views/Assets.svelte";
    import Content from "../views/Content.svelte";
    import Integrations from "../views/Integrations.svelte";
    import Models from "../views/Models.svelte";
    import Traces from "../views/Insights/Traces.svelte";
    import Templates from "../views/Presentation/Templates.svelte";
    import Themes from "../views/Presentation/Themes.svelte";
    import Dock from "../components/Dock.svelte";
    import PresentationTree from "../components/trees/Presentation.svelte";
    import IdentityTree from "../components/trees/Identity.svelte";
    import DashboardTree from "../components/trees/Insights.svelte";
    import Settings from "../views/Settings.svelte";
    import Components from "../views/Presentation/Components.svelte";
    import Flags from "../views/Identity/Flags.svelte";
    import AdditionalSoftware from "../components/modals/AdditionalSoftware.svelte";
    import Security from "../views/Identity/Security.svelte";
    import Accounts from "../views/Identity/Accounts.svelte";
    import Logs from "../views/Insights/Logs.svelte";
    import Servers from "../views/Servers.svelte";
    import Preferences from "../views/Preferences.svelte";
    import Metrics from "../views/Insights/Metrics.svelte";
    import {SvelteSet} from "svelte/reactivity";

    let project = $state<Project>({path: null, config: null, port: null});
    let projectPaths = $state<{ paths: string[] }>({paths: []});
    let assetPaths = $state<{ paths: string[] }>({paths: []});

    let view = $state<{
        parent: ParentView;
        presentation: PresentationChildren;
        template: string | null;
        theme: string | null;
        component: string | null;
        content: string | null;
        asset: string | null;
        insights: InsightsChildren;
        action: string | null;
        model: string | null;
        integration: string | null;
        identity: IdentityChildren;
    }>({
        parent: "insights",
        presentation: "templates",
        template: null,
        theme: null,
        component: null,
        insights: "metrics",
        content: null,
        asset: null,
        action: null,
        model: null,
        integration: null,
        identity: "accounts",
    });

    function setProject(newProject: Project) {
        const [path, paths] = getSetProjPath(newProject.path ?? undefined);

        project.path = path;
        project.config = newProject.config;
        project.port = newProject.port;

        projectPaths.paths = paths as string[];

        view.template =
            newProject.config?.templates?.find((t) => t.idx == 0)?.name ?? null;
        view.action =
            newProject.config?.actions?.find((t) => t.idx == 0)?.name ?? null;
        view.model =
            newProject.config?.models?.find((t) => t.idx == 0)?.name ?? null;
        view.integration =
            newProject.config?.integrations?.find((t) => t.idx == 0)?.name ?? null;

        view.content =
            newProject.config?.content?.definitions?.find((t) => t.idx == 0)?.name ??
            null;
    }

    function setParent(parent: ParentView) {
        view.parent = parent;
    }

    function setPresentationChild(child: PresentationChildren) {
        view.presentation = child;
    }

    function setDashboardChild(child: InsightsChildren) {
        view.insights = child;
    }

    function setIdentityChild(child: IdentityChildren) {
        view.identity = child;
    }

    function setTemplate(template: string) {
        view.template = template;
    }

    function setContent(content: string) {
        view.content = content;
    }

    function setAsset(asset: string) {
        view.asset = asset;
    }

    function setAction(action: string) {
        view.action = action;
    }

    function setModel(model: string) {
        view.model = model;
    }

    function setIntegration(integration: string) {
        view.integration = integration;
    }

    // todo: flags should shift to accounts and models should shift to static
    // todo: static should be renamed to storage.

    setContext("project", {project, setProject});
    setContext("projectPaths", projectPaths);
    setContext("assetPaths", assetPaths);
    setContext("view", {
        view,
        setParent,
        setPresentationChild,
        setTemplate,
        setDashboardChild,
        setContent,
        setAsset,
        setAction,
        setModel,
        setIntegration,
        setIdentityChild,
    });

    let installedComponents: { components: Set<HostComponent> } = $state({
        components: new Set(),
    });

    onMount(async () => {
        installedComponents.components = await checkForInstalledComponents();

        await login();

        const [projPath, projPaths] = getSetProjPath();

        if (projPath) {
            // noinspection ES6MissingAwait
            (async () => {
                const config = await getConfig(projPath);

                const port = await deploy(projPath);

                setProject({path: projPath, config, port});
                projectPaths.paths = projPaths as string[];

                if (config.assets) {
                    const assetPathsJson = await getAssetPaths(
                        projPath,
                        config.assets.dir_path,
                    );

                    const newAssetPaths: string[] = JSON.parse(assetPathsJson);
                    assetPaths.paths = newAssetPaths.map((path) => {
                        return path.replace(projPath + "/./assets/", "");
                    });
                }

                await build(projPath);

                // noinspection ES6MissingAwait
                update(projPath);
                // noinspection ES6MissingAwait
                writeAll(projPath);
                // noinspection ES6MissingAwait
                uploadAll(projPath);
                // noinspection ES6MissingAwait
                installAll(projPath);
            })();
        } else if (projPaths.length > 0) {
            projectPaths.paths = projPaths as string[];
        }
    });

    let languageToolchainsToInstall: { langs: ActionLang[] } = $state({
        langs: [],
    });

    let hostComponentsToInstall: { components: HostComponent[] } = $state({
        components: [],
    });

    $effect(() => {
        const toInstallSet = new SvelteSet<ActionLang>();
        const componentsToInstallSet = new SvelteSet<HostComponent>();

        if (!installedComponents.components.has("ordinary-0.5.28")) {
            componentsToInstallSet.add("ordinary-0.5.28");
        }

        if (!installedComponents.components.has("ordinaryd-0.5.28")) {
            componentsToInstallSet.add("ordinaryd-0.5.28");
        }

        if (!installedComponents.components.has("wasm-bindgen-0.2.105")) {
            componentsToInstallSet.add("wasm-bindgen-0.2.105");
        }

        if (!installedComponents.components.has("wasm-opt-116")) {
            componentsToInstallSet.add("wasm-opt-116");
        }

        project.config?.actions?.forEach((action) => {
            let component: HostComponent | null = null;

            // todo: rust needs to be installed regardless
            if (action.lang == "Rust") {
                // todo: versions probably shouldn't be hard coded
                component = "cargo-1.91.1";
            } else if (action.lang == "JavaScript") {
                // todo: versions probably shouldn't be hard coded
                component = "pnpm-10.23.0";
            }

            if (component && !installedComponents.components.has(component)) {
                toInstallSet.add(action.lang);
            }
        });

        languageToolchainsToInstall.langs = [...toInstallSet];
        hostComponentsToInstall.components = [...componentsToInstallSet];
    });
</script>

<Header/>

<main>
    <Dock/>

    {#if view.parent === "presentation"}
        <PresentationTree/>
        {#if view.presentation === "templates"}
            <Templates/>
        {:else if view.presentation === "themes"}
            <Themes/>
        {:else if view.presentation === "components"}
            <Components/>
        {/if}
    {:else if view.parent === "assets"}
        <Assets/>
    {:else if view.parent === "content"}
        <Content/>
    {:else if view.parent === "actions"}
        <Actions/>
    {:else if view.parent === "models"}
        <Models/>
    {:else if view.parent === "integrations"}
        <Integrations/>
    {:else if view.parent === "identity"}
        <IdentityTree/>
        {#if view.identity === "accounts"}
            <Accounts/>
        {:else if view.identity === "security"}
            <Security/>
        {:else if view.identity === "flags"}
            <Flags/>
        {/if}
    {:else if view.parent === "settings"}
        <Settings/>
    {:else if view.parent === "insights"}
        <DashboardTree/>
        {#if view.insights === "traces"}
            <Traces/>
        {:else if view.insights === "metrics"}
            <Metrics/>
        {:else if view.insights === "logs"}
            <Logs/>
        {/if}
    {:else if view.parent === "projects"}
        <Projects/>
    {:else if view.parent === "servers"}
        <Servers/>
    {:else if view.parent === "preferences"}
        <Preferences/>
    {/if}

    {#each languageToolchainsToInstall.langs as lang (lang)}
        <AdditionalSoftware
                language={lang}
                onclose={() =>
        (languageToolchainsToInstall.langs =
          languageToolchainsToInstall.langs.filter((val) => val !== lang))}
        />
    {/each}
    {#each hostComponentsToInstall.components as component (component)}
        <AdditionalSoftware
                {component}
                onclose={() =>
        (hostComponentsToInstall.components =
          hostComponentsToInstall.components.filter((val) => val !== component))}
        />
    {/each}
</main>
