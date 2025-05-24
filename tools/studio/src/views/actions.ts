import ace from 'ace-builds';
import 'ace-builds/esm-resolver';

import type { AppConfig } from '../types';
import { getSetView, getSetProjPath } from '../state';
import { getFileAsString } from '../bridge';

const actionsList = document.getElementById('actions-list') as HTMLElement;

export function initActions(config: AppConfig) {
    const [view, name] = getSetView();
    const [projPath] = getSetProjPath();

    if (config.actions) {
        const actionEditor = ace.edit('action-editor');
        actionEditor.setTheme("ace/theme/monokai");

        actionsList.innerHTML = '';

        actionEditor.addEventListener('change', () => {
            // todo: on save, build and "install" the action
        });


        config.actions.forEach((action) => {
            const actionLi = document.createElement('li');
            actionLi.textContent = action.name;

            const onClick = async () => {
                getSetView('actions', action.name);

                const actionRs = await getFileAsString(projPath, action.dir_path + '/src/main.rs');
                actionEditor.session.setMode("ace/mode/rust");

                actionEditor.setValue(actionRs);
            };

            if (name === action.name && view === 'actions') onClick();
            actionLi.addEventListener('click', onClick);

            actionsList.appendChild(actionLi);
        });
    }
}