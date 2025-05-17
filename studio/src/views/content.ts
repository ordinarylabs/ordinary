import { getSetView } from '../state';
import type { AppConfig, Field } from '../types';

export function initContent(config: AppConfig) {
    const [view, name] = getSetView();

    const contentList = document.getElementById('content-list');
    const contentCenter = document.getElementById('content-center');
    const contentRight = document.getElementById('content-right');

    if (config.content) {
        config.content.definitions.forEach((def) => {
            const defLi = document.createElement('li');
            defLi.textContent = def.name;


            const onClick = () => {
                getSetView('content', def.name, [defLi]);

                const defMap: { [key: string]: Field } = {};

                def.fields.forEach((field) => {
                    defMap[field.name] = field;
                });

                config.content?.objects.forEach((obj) => {
                    const form = document.createElement('form');

                    obj.fields.forEach((field) => {
                        const defField = defMap[field.name];

                        if (typeof defField.kind === 'string') {
                            if (defField.kind === 'Void' || defField.kind === 'Uuid') return;

                            const label = document.createElement('label');
                            label.textContent = field.name;
                            const input = document.createElement('input');

                            switch (defField.kind) {
                                case 'Bool': {
                                    input.type = 'checkbox'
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