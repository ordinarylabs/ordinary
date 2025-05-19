import { getAssetPaths, getFileAsB64 } from "../bridge";
import { getSetProjPath, getSetView } from "../state";
import type { AppConfig } from "../types";

const assetsList = document.getElementById('assets-list') as HTMLUListElement;

export async function initAssets(config: AppConfig) {
    const [view, name] = getSetView();
    const [projPath] = getSetProjPath();

    const assetsDirPath = config.assets?.dir_path;

    if (assetsDirPath) {
        const assetPathsJson = await getAssetPaths(projPath, assetsDirPath);
        const assetPaths: string[] = JSON.parse(assetPathsJson);

        assetsList.innerHTML = '';

        assetPaths.forEach((path) => {
            // todo: "write" every asset
            // ?? same goes for theme (which will live at /assets/theme.css)

            const display = path.replace(projPath + '/', '').replace(assetsDirPath + '/', '');

            const assetLi = document.createElement('li');
            assetLi.textContent = display;

            const onClick = async () => {
                getSetView('assets', display, [assetLi]);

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
}