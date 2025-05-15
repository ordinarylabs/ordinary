import { open } from '@tauri-apps/plugin-dialog';

import { getSetProjPath } from './state';
import { build, deploy, getConfig, installAll, login, uploadAll, writeAll } from './bridge';

import { initPages, initActions, initAssets, initModels } from './views';

window.addEventListener('DOMContentLoaded', async () => {
  const projPath = getSetProjPath();

  // todo: "deploy" the project's config via http request

  const config = await getConfig(projPath);

  const domainEl = document.getElementById('domain');
  if (domainEl) domainEl.textContent = config.domain;

  const openBtn = document.getElementById('open-btn') as HTMLButtonElement;
  openBtn.addEventListener('click', async () => {
    const file = await open({
      multiple: false,
      directory: false,
      filters: [{
        name: 'Ordinary',
        extensions: ['toml'],
      }],
    });

    const newProjPath = file?.replace('/ordinary.toml', '');
    getSetProjPath(newProjPath);
  });

  await initAssets(config);
  initPages(config);
  initModels(config);
  initActions(config);

  // setup
  await build(projPath);
  await login();
  await deploy(projPath);
  await writeAll(projPath);
  await uploadAll(projPath);
  await installAll(projPath);
});
