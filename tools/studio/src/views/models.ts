import { getSetView } from "../state";
import type { AppConfig } from "../types";

const modelsList = document.getElementById('models-list') as HTMLUListElement;

export function initModels(config: AppConfig) {
    const [view, name] = getSetView();

    if (config.models) {
        // todo: on change, re "deploy" app to get schema updates
        // ?? same goes for content & integrations

        modelsList.innerHTML = '';

        config.models.forEach((model) => {
            console.log(model);

            // !! evaluate https://svelteflow.dev/api-reference
            // !! for ERD/flow diagram. would require switching to svelte.

            const modelLi = document.createElement('li');
            modelLi.textContent = model.name;

            const onClick = async () => {
                getSetView('models', model.name, [modelLi]);
            };

            if (name === model.name && view === 'models') onClick();
            modelLi.addEventListener('click', onClick);

            modelsList?.appendChild(modelLi);
        });
    }
}