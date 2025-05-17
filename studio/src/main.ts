import { open } from '@tauri-apps/plugin-dialog';

import { getSetProjPath } from './state';
import { build, deploy, getConfig, installAll, login, uploadAll, writeAll } from './bridge';

import { initPages, initActions, initAssets, initModels } from './views';
import { initContent } from './views/content';

window.addEventListener('DOMContentLoaded', async () => {
  const projPath = getSetProjPath();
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

    const newProjPath = file?.replace('/ordinary.json', '');
    getSetProjPath(newProjPath);
  });

  await login();
  const port = await deploy(projPath);
  console.log(port);

  await initAssets(config);
  initPages(config, port);
  initModels(config);
  initActions(config);
  await initContent(config);

  // setup
  await build(projPath);
  await writeAll(projPath);
  await uploadAll(projPath);
  await installAll(projPath);
});
