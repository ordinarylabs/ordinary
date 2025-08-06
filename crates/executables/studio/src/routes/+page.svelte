<script lang="ts">
  import Header from "../components/Header.svelte";

  import { onMount, setContext } from "svelte";

  import { getSetProjPath } from "../state";
  import type {
    ActionLang,
    IdentityChildren,
    InteractionChildren,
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
  import Overview from "../views/Overview.svelte";
  import Templates from "../views/Templates.svelte";
  import Themes from "../views/Themes.svelte";
  import Dock from "../components/Dock.svelte";
  import PresentationTree from "../components/trees/Presentation.svelte";
  import StaticTree from "../components/trees/Static.svelte";
  import InteractionTree from "../components/trees/Interaction.svelte";
  import IdentityTree from "../components/trees/Identity.svelte";
  import Settings from "../views/Settings.svelte";
  import Components from "../views/Components.svelte";
  import Flags from "../views/Flags.svelte";
  import AdditionalSoftware from "../components/modals/AdditionalSoftware.svelte";
  import Security from "../views/Security.svelte";
  import Accounts from "../views/Accounts.svelte";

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
  });

  function setProject(newProject: Project) {
    const [path, paths] = getSetProjPath(newProject.path ?? undefined);

    project.path = path;
    project.config = newProject.config;
    project.port = newProject.port;

    projectPaths.paths = paths as string[];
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
  });

  let installedComponents: { langs: Set<ActionLang> } = $state({
    langs: new Set(),
  });

  onMount(async () => {
    const installedComponentLangs = await checkForInstalledComponents();
    installedComponents.langs = installedComponentLangs;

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

  $effect(() => {
    const toInstallSet = new Set<ActionLang>();

    project.config?.actions?.forEach((action) => {
      if (!installedComponents.langs.has(action.lang)) {
        toInstallSet.add(action.lang);
      }
    });

    languageToolchainsToInstall.langs = [...toInstallSet];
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
      <Overview />
    {/if}
    <Dock />
    {#each languageToolchainsToInstall.langs as lang}
      <AdditionalSoftware
        language={lang}
        onclose={() =>
          (languageToolchainsToInstall.langs =
            languageToolchainsToInstall.langs.filter((val) => val != lang))}
      />
    {/each}
  {:else}
    <Projects />
  {/if}
</main>
