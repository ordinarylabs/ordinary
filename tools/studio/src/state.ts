export function getSetProjPath(projPath?: string) {
    const projPaths = new Set<string>(JSON.parse(localStorage.getItem('PROJ_PATHS') ?? '[]'));

    if (typeof projPath === 'string') {
        projPaths.add(projPath);
        localStorage.setItem('PROJ_PATHS', JSON.stringify([...projPaths]));
        localStorage.setItem('PROJ_PATH', projPath);

        return [projPath, [...projPaths]] as const;
    } else {
        return [localStorage.getItem('PROJ_PATH') ?? null, [...projPaths]] as const;
    }
}