// @ts-check
/** @type {typeof import("ordinary:function/component@1.0.0").component} */
export const component = {
    setup() {},
    call(_ctx, input, _claims) {
        return [input, 0, []];
    },
    render(_ctx, params, _code, metadata) {
        const encoded = new TextEncoder().encode(params);
        metadata.push(["content-type", "text/plain"]);
        return [encoded, 200, metadata];
    },
};