import { getSetView } from "../state";
import type { AppConfig } from "../types";

export function initModels(config: AppConfig) {
    const [view, name] = getSetView();

    if (config.models) {
        // todo: on change, re "deploy" app to get schema updates
        // ?? same goes for content & integrations

        const modelsList = document.getElementById('models-list');

        config.models.forEach((model) => {
            const modelLi = document.createElement('li');
            modelLi.textContent = model.name;

            const onClick = () => {
                getSetView('models', model.name, [modelLi]);
                console.log(model.fields);
            };

            if (name === model.name && view === 'models') onClick();
            modelLi.addEventListener('click', onClick);

            modelsList?.appendChild(modelLi);
        });
    }
}