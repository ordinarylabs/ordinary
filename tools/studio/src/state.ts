export function getSetProjPath(projPath?: string) {
    const projPaths = new Set<string>(JSON.parse(localStorage.getItem('PROJ_PATHS') ?? '[]'));

    if (typeof projPath === 'string') {
        projPaths.add(projPath);
        localStorage.setItem('PROJ_PATHS', JSON.stringify([...projPaths]));
        localStorage.setItem('PROJ_PATH', projPath);

        return [projPath, [...projPaths]] as const;
    } else {
        return [localStorage.getItem('PROJ_PATH') ?? '', [...projPaths]] as const;
    }
}

let prevSelectedElements: HTMLElement[] = [];

const assetsCenter = document.getElementById('assets-center') as HTMLElement;
const templatesCenter = document.getElementById('templates-center') as HTMLElement;
const modelsCenter = document.getElementById('models-center') as HTMLElement;
const actionsCenter = document.getElementById('actions-center') as HTMLElement;
const contentCenter = document.getElementById('content-center') as HTMLElement;

const assetsRight = document.getElementById('assets-right') as HTMLElement;
const templatesRight = document.getElementById('templates-right') as HTMLElement;
const modelsRight = document.getElementById('models-right') as HTMLElement;
const actionsRight = document.getElementById('actions-right') as HTMLElement;
const contentRight = document.getElementById('content-right') as HTMLElement;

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

export function getSetView(inView?: string, inName?: string, selectedElements?: HTMLElement[]) {
    const [view, name] = (() => {
        if (typeof inView === 'string' && typeof inName === 'string') {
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


    all.forEach((el) => {
        el.classList.add('hidden');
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