import ace from 'ace-builds';
import 'ace-builds/esm-resolver';

import type { AppConfig } from '../types';
import { getSetView, getSetProjPath } from '../state';
import { build, deploy, getFileAsString, upload, writeStringToFile } from '../bridge';

export function initPages(config: AppConfig, port: number) {
    const [view, name] = getSetView();
    const projPath = getSetProjPath();

    if (config.templates) {
        const templateEditor = ace.edit('template-editor');
        templateEditor.setTheme("ace/theme/monokai");

        const templatePreviewIFrame = document.getElementById('template-preview-iframe') as HTMLIFrameElement;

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
                getSetView('templates', template.name, [templateLi]);

                const templateFile = await getFileAsString(projPath, template.path);

                const ext = template.path.split('.').at(-1);

                switch (ext) {
                    case 'html': {
                        templateEditor.session.setMode("ace/mode/html");
                    }
                }

                templateEditor.removeAllListeners('change');
                templateEditor.setValue(templateFile);

                let templateDebounce;

                templateEditor.addEventListener('change', () => {
                    if (templateDebounce) clearTimeout(templateDebounce);

                    templateDebounce = setTimeout(async () => {
                        const value = templateEditor.getValue();
                        await writeStringToFile(projPath, template.path, value);

                        await build(projPath);
                        await upload(projPath, template.name);

                        templatePreviewIFrame.src = templatePreviewIFrame.src;

                        templateDebounce = null;
                    }, 500);
                });

                templatePreviewIFrame.src = `http://localhost:${port}${template.route}`;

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
}