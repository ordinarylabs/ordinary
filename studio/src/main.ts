import { invoke } from "@tauri-apps/api/core";

import ace from 'ace-builds';
import 'ace-builds/esm-resolver';

async function getConfig(path): Promise<string> {
  return await invoke('get_config', { path });
}

async function getAssetPaths(projPath, assetsDirPath): Promise<string> {
  return await invoke('get_assets_paths', { projPath, assetsDirPath });
}

async function getFile(projPath, filePath): Promise<string> {
  return await invoke('get_file', { projPath, filePath });
}

async function getFileAsB64(projPath, filePath): Promise<string> {
  return await invoke('get_file_as_b64', { projPath, filePath });
}

function changeView(inView?: string, inName?: string) {
  const [view, name] = (() => {
    if (inView && inName) {
      localStorage.setItem('VIEW', inView);
      localStorage.setItem('NAME', inName);
  
      return [inView, inName];
    } else {
      return [localStorage.getItem('VIEW'), localStorage.getItem('NAME')];
    }
  })();

  const assetsCenter = document.getElementById('assets-center');
  const templatesCenter = document.getElementById('templates-center');
  const modelsCenter = document.getElementById('models-center');
  const actionsCenter = document.getElementById('actions-center');

  const assetsRight = document.getElementById('assets-right');
  const templatesRight = document.getElementById('templates-right');
  const modelsRight = document.getElementById('models-right');
  const actionsRight = document.getElementById('actions-right');

  const all = [
    assetsCenter,
    templatesCenter,
    modelsCenter,
    actionsCenter,

    assetsRight,
    templatesRight,
    modelsRight,
    actionsRight,
  ];

  all.forEach((el) => {
    el?.classList.add('hidden');
  });

  switch (view) {
    case 'assets': {
      assetsCenter?.classList.remove('hidden');
      assetsRight?.classList.remove('hidden');
      break;
    }
    case 'templates': {
      templatesCenter?.classList.remove('hidden');
      templatesRight?.classList.remove('hidden');
      break;
    }
    case 'models': {
      modelsCenter?.classList.remove('hidden');
      modelsRight?.classList.remove('hidden');
      break;
    }
    case 'actions': {
      actionsCenter?.classList.remove('hidden');
      actionsRight?.classList.remove('hidden');
      break;
    }
  }

  return [view, name];
}

interface AppConfig {
  domain: string,
  assets?: {
    dir_path: string,
  },
  templates: {
    name: string,
    path: string,
    cache: string,
    mime: string,
    route: string,
    fields: { Fixed: { 
      fields: {
        name: string,
        value: string,
      }[]
    } } | { Model: {
      name: string,
      fields: {
        name: string,
        bind: { Token: {
          field: string,
        } } | { Segment: {
          name: string,
        } } | { Param: {
          name: string,
        } }
      }[]
    } }
  }[],
  actions: {
    name: string,
    dir_path: string,
  }[],
  models: {
    name: string,
    fields: {
      idx: number,
      name: string,
      kind: string,
      indexed?: boolean,
      unique?: boolean,
    }[]
  }[],
}

window.addEventListener('DOMContentLoaded', async () => {
  const [view, name] = changeView();

  const projPath = '/Users/seanwatters/Development/Ordinary/examples/blog';

  const configJson = await getConfig(projPath);

  const config: AppConfig = JSON.parse(configJson);

  const domainEl = document.getElementById('domain');
  if (domainEl) domainEl.textContent = config.domain;

  const assetsDirPath = config.assets?.dir_path;

  if (assetsDirPath) {
    const assetPathsJson = await getAssetPaths(projPath, assetsDirPath);
    const assetPaths = JSON.parse(assetPathsJson);

    const assetsList = document.getElementById('assets-list');

    assetPaths.forEach((path) => {
      const display = path.replace(projPath + '/', '').replace(assetsDirPath + '/', '');

      const assetLi = document.createElement('li');
      assetLi.textContent = display;

      const onClick = async () => {
        changeView('assets', display);

        const assetPreview = document.getElementById('asset-preview');
        if (assetPreview) assetPreview.innerHTML = '';

        const ext = display.split('.').at(-1);

        switch (ext) {
          case 'png': {
            let imgEl = document.createElement('img');
            imgEl.src = `data:image/png;base64, ${await getFileAsB64(projPath, assetsDirPath + '/' + display)}`
      
            assetPreview?.appendChild(imgEl);
            break;
          }
            
        }
      };

      if (name === display && view === 'assets') onClick();
      assetLi.addEventListener('click', onClick);
      
      assetsList?.appendChild(assetLi);
    });
  }

  if (config.templates) {
    const templateEditor = ace.edit('template-editor');
    templateEditor.setTheme("ace/theme/monokai");
  
    templateEditor.addEventListener('change', () => {
      // * send the template down to the rust code
      // * the rust code will then attempt to compile it
      // * if compilation succeeds it will send it off to the server that the iframe observes
    });

    const templatesList = document.getElementById('templates-list');
    const templateConfigForm = document.getElementById('template-config-form') as HTMLFormElement;

    const templateNameInput = document.getElementById('template-name') as HTMLInputElement;
    const templateRouteInput = document.getElementById('template-route') as HTMLInputElement;
    const templatePathInput = document.getElementById('template-path') as HTMLInputElement;

    const templateCacheSelect = document.getElementById('template-cache') as HTMLSelectElement;
    const templateMIMESelect = document.getElementById('template-mime') as HTMLSelectElement;

    const inputFields = [templateNameInput, templateRouteInput, templatePathInput];
    const selectFields = [templateCacheSelect, templateMIMESelect];



    config.templates.forEach((template) => {   
      const templateLi = document.createElement('li');
      templateLi.textContent = template.name;

      const onClick = async () => {
        changeView('templates', template.name);

        const templateFile = await getFile(projPath, template.path);

        const ext = template.path.split('.').at(-1);

        switch (ext) {
          case 'html': {
            templateEditor.session.setMode("ace/mode/html");
          }
        }

        templateEditor.setValue(templateFile);

        templateNameInput.value = template.name;
        templateRouteInput.value = template.route;
        templateCacheSelect.value = template.cache;
        templatePathInput.value = template.path;
        templateMIMESelect.value = template.mime;

        inputFields.forEach((el) => {
          el.addEventListener('input', () => {
            console.log('input: ', el.value);
          });
        });

        selectFields.forEach((el) => {
          el.addEventListener('change', () => {
            console.log('change: ', el.value);
          });
        });

        templateConfigForm.addEventListener('submit', (e) => {
          e.preventDefault();

          console.log('submitted');
        });
      };

      if (name === template.name && view === 'templates') onClick();
      templateLi.addEventListener('click', onClick);
      
      templatesList?.appendChild(templateLi);
    });
  }

  if (config.models) {
    const modelsList = document.getElementById('models-list');

    config.models.forEach((model) => {
      const modelLi = document.createElement('li');
      modelLi.textContent = model.name;

      const onClick = () => {
        changeView('models', model.name);
        console.log(model.fields);
      };

      if (name === model.name && view === 'models') onClick();
      modelLi.addEventListener('click', onClick);

      modelsList?.appendChild(modelLi);
    });
  }

  if (config.actions) {
    const actionEditor = ace.edit('action-editor');
    actionEditor.setTheme("ace/theme/monokai");

    const actionsList = document.getElementById('actions-list');

    config.actions.forEach((action) => {
      const actionLi = document.createElement('li');
      actionLi.textContent = action.name;

      const onClick = async () => {
        changeView('actions', action.name);

        const actionRs = await getFile(projPath, action.dir_path + '/src/main.rs');
        actionEditor.session.setMode("ace/mode/rust");

        actionEditor.setValue(actionRs);
      };

      if (name === action.name && view === 'actions') onClick();
      actionLi.addEventListener('click', onClick);

      actionsList?.appendChild(actionLi);
    });
  }
});
