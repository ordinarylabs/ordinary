export function getSetProjPath(projPath?: string) {
    if (projPath) {
        localStorage.setItem('PROJ_PATH', projPath);

        return projPath;
    } else {
        return localStorage.getItem('PROJ_PATH') ?? '';
    }
}

let prevSelectedElements: HTMLElement[] = [];

export function getSetView(inView?: string, inName?: string, selectedElements?: HTMLElement[]) {
    const [view, name] = (() => {
        if (inView && inName) {
            localStorage.setItem('VIEW', inView);
            localStorage.setItem('NAME', inName);

            return [inView, inName];
        } else {
            return [localStorage.getItem('VIEW'), localStorage.getItem('NAME')];
        }
    })();

    prevSelectedElements.forEach((el) => {
        el.classList.remove('selected');
    });

    selectedElements?.forEach((el) => {
        el.classList.add('selected');
    });

    prevSelectedElements = selectedElements ?? [];

    const assetsCenter = document.getElementById('assets-center');
    const templatesCenter = document.getElementById('templates-center');
    const modelsCenter = document.getElementById('models-center');
    const actionsCenter = document.getElementById('actions-center');
    const contentCenter = document.getElementById('content-center');

    const assetsRight = document.getElementById('assets-right');
    const templatesRight = document.getElementById('templates-right');
    const modelsRight = document.getElementById('models-right');
    const actionsRight = document.getElementById('actions-right');
    const contentRight = document.getElementById('content-right');

    const all = [
        assetsCenter,
        templatesCenter,
        modelsCenter,
        actionsCenter,
        contentCenter,

        assetsRight,
        templatesRight,
        modelsRight,
        actionsRight,
        contentRight,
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
        case 'content': {
            contentCenter?.classList.remove('hidden');
            contentRight?.classList.remove('hidden');
            break;
        }
    }

    return [view, name];
}