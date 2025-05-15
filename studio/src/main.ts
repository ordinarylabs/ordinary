import { open } from '@tauri-apps/plugin-dialog';

import { getSetProjPath } from './state';
import { deploy, getConfig, login, upload, write, writeAll } from './bridge';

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

  // todo: only run on start
  await login();
  // todo: only run on change
  await deploy(projPath);

  // await write(projPath, 'nested/numbers.png');
  await writeAll(projPath);

  await upload(projPath, 'signup');

  await initAssets(config);
  initPages(config);
  initModels(config);
  initActions(config);
});
