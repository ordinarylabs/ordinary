function setup()
end

function call(_ctx, input, _claims)
    return input, 0, {}
end

function render(_ctx, params, _code, metadata)
    metadata["content-type"] = "text/plain"
    return params, 200, metadata
end
