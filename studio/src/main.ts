import { open } from '@tauri-apps/plugin-dialog';

import { getSetProjPath, getSetView } from './state';
import { build, deploy, getConfig, installAll, login, update, uploadAll, writeAll } from './bridge';

import { initTemplates, initActions, initAssets, initModels } from './views';
import { initContent } from './views/content';

const ordinaryLogo = document.getElementById('logo') as HTMLElement;

const projectsView = document.getElementById('projects') as HTMLElement;
const leftPane = document.getElementById('left') as HTMLElement;
const domainEl = document.getElementById('domain') as HTMLElement;
const openBtn = document.getElementById('open-btn') as HTMLButtonElement;
const projectList = document.getElementById('project-list') as HTMLUListElement;

window.addEventListener('DOMContentLoaded', async () => {
  const [projPath, projPaths] = getSetProjPath();

  const openFile = async () => {
    const file = await open({
      multiple: false,
      directory: false,
      filters: [{
        name: 'ordinary',
        extensions: ['json'],
      }],
    });

    if (file) {
      const newProjPath = file.replace('/ordinary.json', '');
      selectProject(newProjPath);
    }
  };

  ordinaryLogo.addEventListener('click', unselectProject);
  openBtn.addEventListener('click', openFile);

  await login();

  if (projPath.length > 0) {
    selectProject(projPath);
  } else {
    projPaths.forEach(async (path) => {
      if (path.length > 0) {
        const projectLi = document.createElement('li');
        projectLi.classList.add('project');

        const config = await getConfig(path);

        projectLi.textContent = config.domain;

        projectLi.addEventListener('click', () => {
          selectProject(path);
        });

        projectList.appendChild(projectLi);
      }
    });
  }
});

function unselectProject() {
  getSetProjPath('');
  getSetView('', '');

  projectsView.classList.remove('hidden');
  leftPane.classList.add('hidden');
}

async function selectProject(projPath: string) {
  getSetProjPath(projPath);

  projectsView.classList.add('hidden');
  leftPane.classList.remove('hidden');

  const config = await getConfig(projPath);

  domainEl.textContent = config.domain;

  const port = await deploy(projPath);
  await update(projPath);

  // initialize editor pages
  await initAssets(config);
  initTemplates(config, port);
  initModels(config);
  initActions(config);
  await initContent(config);

  // update deployment environment
  await build(projPath);
  await writeAll(projPath);
  await uploadAll(projPath);
  await installAll(projPath);
}
