import ace from 'ace-builds';
import 'ace-builds/esm-resolver';

import type { AppConfig } from '../types';
import { getSetView, getSetProjPath } from '../state';
import { getFileAsString } from '../bridge';

export function initPages(config: AppConfig, port: number) {
    const [view, name] = getSetView();
    const projPath = getSetProjPath();

    if (config.templates) {
        const templateEditor = ace.edit('template-editor');
        templateEditor.setTheme("ace/theme/monokai");

        templateEditor.addEventListener('change', () => {
            // * send the template down to the rust code
            // * the rust code will then attempt to compile it
            // * if compilation succeeds it will send it off to the server that the iframe observes

            // todo: on change, build and "upload" the template
        });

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
            // todo: build and upload each template
            const templateLi = document.createElement('li');
            templateLi.textContent = template.name;

            const onClick = async () => {
                getSetView('templates', template.name);

                const templateFile = await getFileAsString(projPath, template.path);

                const ext = template.path.split('.').at(-1);

                switch (ext) {
                    case 'html': {
                        templateEditor.session.setMode("ace/mode/html");
                    }
                }

                templateEditor.setValue(templateFile);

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