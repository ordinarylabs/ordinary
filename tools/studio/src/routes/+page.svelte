<script lang="ts">
  import Header from "../components/Header.svelte";
  import Tree from "../components/Tree.svelte";

  import { onMount, setContext } from "svelte";

  import { getSetProjPath } from "../state";
  import type { AppConfig, ParentView, Project } from "../types";
  import {
    build,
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
  import Identity from "../views/Identity.svelte";
  import Integrations from "../views/Integrations.svelte";
  import Models from "../views/Models.svelte";
  import System from "../views/Explorer.svelte";
  import Templates from "../views/Templates.svelte";
  import Themes from "../views/Themes.svelte";

  let project = $state<Project>({ path: null, config: null, port: null });
  let projectPaths = $state<{ paths: string[] }>({ paths: [] });
  let assetPaths = $state<{ paths: string[] }>({ paths: [] });
  let view = $state<{ view: [ParentView, string] | null }>({ view: null });

  function setProject(newProject: Project) {
    const [path, paths] = getSetProjPath(newProject.path ?? undefined);

    project.path = path;
    project.config = newProject.config;
    project.port = newProject.port;

    projectPaths.paths = paths as string[];
  }

  function setView(newView: [ParentView, string]) {
    view.view = newView;
  }

  setContext("project", { project, setProject });
  setContext("projectPaths", projectPaths);
  setContext("assetPaths", assetPaths);
  setContext("view", { view, setView });

  onMount(async () => {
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
          assetPaths.paths = newAssetPaths;
        }

        await update(projPath);
        await build(projPath);
        await writeAll(projPath);
        await uploadAll(projPath);
        await installAll(projPath);
      })();
    } else if (projPaths.length > 0) {
      projectPaths.paths = projPaths as string[];
    }
  });
</script>

<Header />

<main>
  {#if project.path}
    <Tree />
    {#if view?.view?.[0] == "actions"}
      <Actions />
    {:else if view?.view?.[0] == "assets"}
      <Assets />
    {:else if view?.view?.[0] == "templates"}
      <Templates />
    {:else if view?.view?.[0] == "themes"}
      <Themes />
    {:else if view?.view?.[0] == "integrations"}
      <Integrations />
    {:else if view?.view?.[0] == "models"}
      <Models />
    {:else if view?.view?.[0] == "explorer"}
      <System />
    {:else if view?.view?.[0] == "content"}
      <Content />
    {:else if view?.view?.[0] == "identity"}
      <Identity />
    {/if}
  {:else}
    <Projects />
  {/if}
</main>
