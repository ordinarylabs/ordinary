import { getFileAsString } from '../bridge';
import { getSetProjPath, getSetView } from '../state';
import type { AppConfig, ContentObject, Field } from '../types';

export async function initContent(config: AppConfig) {
    const [view, name] = getSetView();
    const projPath = getSetProjPath();

    const contentList = document.getElementById('content-list') as HTMLElement;
    const contentCenter = document.getElementById('content-center') as HTMLElement;
    const contentRight = document.getElementById('content-right') as HTMLElement;

    if (config.flags) {
        const flagsLi = document.createElement('li');
        flagsLi.textContent = 'flags';

        const onClick = () => {
            getSetView('content', 'flags', [flagsLi]);
            contentCenter.innerHTML = '<h4>Flags<h4>';

            config.flags?.declarations.forEach((flag) => {
                console.log(flag);
            });
        };


        if (name === 'flags' && view === 'content') onClick();
        flagsLi.addEventListener('click', onClick);

        contentList?.appendChild(flagsLi);
    }

    if (config.globals) {
        const globalsLi = document.createElement('li');
        globalsLi.textContent = 'globals';

        const onClick = () => {
            getSetView('content', 'globals', [globalsLi]);
            contentCenter.innerHTML = '<h4>Globals<h4>';

            config.globals?.declarations.forEach((declaration) => {
                console.log(declaration);
            });
        };



        if (name === 'globals' && view === 'content') onClick();
        globalsLi.addEventListener('click', onClick);

        contentList?.appendChild(globalsLi);
    }


    if (config.content) {
        const contentJson = await getFileAsString(projPath, config.content?.file_path ?? '');
        const objects: ContentObject[] = JSON.parse(contentJson);

        config.content.definitions.forEach((def) => {
            const defLi = document.createElement('li');
            defLi.textContent = def.name;

            const onClick = () => {
                getSetView('content', def.name, [defLi]);
                contentCenter.innerHTML = '<h4>Objects<h4>';

                const defMap: { [key: string]: Field } = {};

                def.fields.forEach((field) => {
                    defMap[field.name] = field;

                    // todo: hydrate the definition form on the right
                });

                objects.forEach((obj) => {
                    const form = document.createElement('form');

                    obj.fields.forEach((field) => {
                        const defField = defMap[field.name];

                        if (defField.indexed) {
                            // todo: identify indexed field
                        }

                        if (defField.unique) {
                            // todo: identify and validate uniqueness
                        }

                        if (typeof defField.kind === 'string') {
                            if (defField.kind === 'Void' || defField.kind === 'Uuid') return;

                            const label = document.createElement('label');
                            label.textContent = field.name;
                            const input = document.createElement('input');

                            switch (defField.kind) {
                                case 'Bool': {
                                    input.type = 'checkbox';
                                    break;
                                }
                                // todo: manage limits based on kind
                                case 'U8':
                                case 'I8':
                                case 'U16':
                                case 'I16':
                                case 'U32':
                                case 'I32':
                                case 'U64':
                                case 'I64':
                                case 'F32':
                                case 'F64': {
                                    input.type = 'number';
                                    input.value = field.value;
                                    break;
                                }
                                case 'Blob': {
                                    // todo: figure out how to represent the current asset
                                    input.type = 'file';
                                }
                                case 'String': {
                                    input.value = field.value;
                                    break;
                                }
                                default:
                                    break;
                            }

                            label.appendChild(input);
                            form.appendChild(label);
                        } else {

                            if (defField.kind.List) {
                                console.log(defField.kind.List.kind);
                            }

                            if (defField.kind.Object) {
                                console.log(defField.kind.Object.name);
                                console.log(defField.kind.Object.fields);
                            }
                        }
                    });

                    contentCenter?.appendChild(form);
                });
            };

            if (name === def.name && view === 'content') onClick();
            defLi.addEventListener('click', onClick);

            contentList?.appendChild(defLi);
        });
    }
}