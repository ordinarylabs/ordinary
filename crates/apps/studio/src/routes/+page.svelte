<script lang="ts">
  import Header from "../components/Header.svelte";

  import { onMount, setContext } from "svelte";

  import { getSetProjPath } from "../state";
  import type {
    ActionLang,
    HostComponent,
    IdentityChildren,
    InteractionChildren,
    OverviewChildren,
    ParentView,
    PresentationChildren,
    Project,
    StaticChildren,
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
  import System from "../views/System.svelte";
  import Templates from "../views/Templates.svelte";
  import Themes from "../views/Themes.svelte";
  import Dock from "../components/Dock.svelte";
  import PresentationTree from "../components/trees/Presentation.svelte";
  import StaticTree from "../components/trees/Static.svelte";
  import InteractionTree from "../components/trees/Interaction.svelte";
  import IdentityTree from "../components/trees/Identity.svelte";
  import OverviewTree from "../components/trees/Overview.svelte";
  import Settings from "../views/Settings.svelte";
  import Components from "../views/Components.svelte";
  import Flags from "../views/Flags.svelte";
  import AdditionalSoftware from "../components/modals/AdditionalSoftware.svelte";
  import Security from "../views/Security.svelte";
  import Accounts from "../views/Accounts.svelte";
  import Performance from "../views/Performance.svelte";
  import Logs from "../views/Logs.svelte";

  let project = $state<Project>({ path: null, config: null, port: null });
  let projectPaths = $state<{ paths: string[] }>({ paths: [] });
  let assetPaths = $state<{ paths: string[] }>({ paths: [] });

  let view = $state<{
    parent: ParentView;
    presentation: PresentationChildren;
    template: string | null;
    theme: string | null;
    component: string | null;
    static: StaticChildren;
    content: string | null;
    asset: string | null;
    interaction: InteractionChildren;
    action: string | null;
    model: string | null;
    integration: string | null;
    identity: IdentityChildren;
    overview: OverviewChildren;
  }>({
    parent: "presentation",
    presentation: "templates",
    template: null,
    theme: null,
    component: null,
    static: "content",
    content: null,
    asset: null,
    interaction: "actions",
    action: null,
    model: null,
    integration: null,
    identity: "accounts",
    overview: "system",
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

  function setStaticChild(child: StaticChildren) {
    view.static = child;
  }

  function setInteractionChild(child: InteractionChildren) {
    view.interaction = child;
  }

  function setIdentityChild(child: IdentityChildren) {
    view.identity = child;
  }

  function setOverviewChild(child: OverviewChildren) {
    view.overview = child;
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

  setContext("project", { project, setProject });
  setContext("projectPaths", projectPaths);
  setContext("assetPaths", assetPaths);
  setContext("view", {
    view,
    setParent,
    setPresentationChild,
    setTemplate,
    setStaticChild,
    setContent,
    setAsset,
    setInteractionChild,
    setAction,
    setModel,
    setIntegration,
    setIdentityChild,
    setOverviewChild,
  });

  let installedComponents: { components: Set<HostComponent> } = $state({
    components: new Set(),
  });

  onMount(async () => {
    const newInstalledComponents = await checkForInstalledComponents();
    installedComponents.components = newInstalledComponents;

    await login();

    const [projPath, projPaths] = getSetProjPath();

    if (projPath) {
      (async () => {
        const config = await getConfig(projPath);

        const port = await deploy(projPath);

        setProject({ path: projPath, config, port });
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

        update(projPath);
        writeAll(projPath);
        uploadAll(projPath);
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
    const toInstallSet = new Set<ActionLang>();
    const componentsToInstallSet = new Set<HostComponent>();

    if (!installedComponents.components.has("ordinary-0.5.26")) {
      componentsToInstallSet.add("ordinary-0.5.26");
    }

    if (!installedComponents.components.has("ordinaryd-0.5.26")) {
      componentsToInstallSet.add("ordinaryd-0.5.26");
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
        component = "cargo-1.90.0";
      } else if (action.lang == "JavaScript") {
        // todo: versions probably shouldn't be hard coded
        component = "pnpm-10.20.0";
      }

      if (component && !installedComponents.components.has(component)) {
        toInstallSet.add(action.lang);
      }
    });

    languageToolchainsToInstall.langs = [...toInstallSet];
    hostComponentsToInstall.components = [...componentsToInstallSet];
  });
</script>

<Header />

<main>
  {#if project.path}
    {#if view.parent == "presentation"}
      <PresentationTree />
      {#if view.presentation == "templates"}
        <Templates />
      {:else if view.presentation == "themes"}
        <Themes />
      {:else if view.presentation == "components"}
        <Components />
      {/if}
    {:else if view.parent == "static"}
      <StaticTree />
      {#if view.static == "assets"}
        <Assets />
      {:else if view.static == "content"}
        <Content />
      {:else if view.static == "flags"}
        <Flags />
      {/if}
    {:else if view.parent == "interaction"}
      <InteractionTree />
      {#if view.interaction == "actions"}
        <Actions />
      {:else if view.interaction == "models"}
        <Models />
      {:else if view.interaction == "integrations"}
        <Integrations />
      {/if}
    {:else if view.parent == "identity"}
      <IdentityTree />
      {#if view.identity == "accounts"}
        <Accounts />
      {:else if view.identity == "security"}
        <Security />
      {/if}
    {:else if view.parent == "settings"}
      <Settings />
    {:else if view.parent == "overview"}
      <OverviewTree />
      {#if view.overview == "system"}
        <System />
      {:else if view.overview == "performance"}
        <Performance />
      {:else if view.overview == "logs"}
        <Logs />
      {/if}
    {/if}
    <Dock />
  {:else}
    <Projects />
  {/if}
  {#each languageToolchainsToInstall.langs as lang}
    <AdditionalSoftware
      language={lang}
      onclose={() =>
        (languageToolchainsToInstall.langs =
          languageToolchainsToInstall.langs.filter((val) => val != lang))}
    />
  {/each}
  {#each hostComponentsToInstall.components as component}
    <AdditionalSoftware
      {component}
      onclose={() =>
        (hostComponentsToInstall.components =
          hostComponentsToInstall.components.filter((val) => val != component))}
    />
  {/each}
</main>
