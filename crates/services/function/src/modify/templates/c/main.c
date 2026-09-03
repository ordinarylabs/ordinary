#include ".ordinary/{{ name }}/component.h"
#include <stdio.h>
#include <stdlib.h>

bool exports_ordinary_guest_component_setup(component_string_t *err) {
    return true;
}

bool exports_ordinary_guest_component_call(exports_ordinary_guest_component_own_ctx_t ctx, exports_ordinary_guest_component_input_t *input, exports_ordinary_guest_component_claims_t *maybe_claims, exports_ordinary_guest_component_tuple3_output_code_metadata_t *ret, component_string_t *err) {
    size_t output_len = input->len;
    uint8_t output[output_len];

    for (int i = 0; i < output_len; i++) {
        output[i] = input->ptr[i];
    }

    // set the output to input
    ret->f0.len = output_len;
    ret->f0.ptr = output;
    // free the input after it was cloned into output
    component_string_free(input);
    // set code to 0
    ret->f1 = 0;
    // set metadata to empty
    ret->f2.ptr = (component_tuple2_string_string_t *)malloc(0 * sizeof(component_tuple2_string_string_t));
    ret->f2.len = 0;

    // no error
    return true;
}

bool exports_ordinary_guest_component_render(exports_ordinary_guest_component_own_ctx_t ctx, exports_ordinary_guest_component_output_t *params, exports_ordinary_guest_component_code_t code, exports_ordinary_guest_component_metadata_t *metadata, exports_ordinary_guest_component_tuple3_body_code_metadata_t *ret, component_string_t *err) {
    size_t body_len = params->len;
    uint8_t body[body_len];

    for (int i = 0; i < body_len; i++) {
        body[i] = params->ptr[i];
    }

    // set the body to params
    ret->f0.len = body_len;
    ret->f0.ptr = body;
    // free the input after it was copied into body
    component_string_free(params);
    // set code to 200
    ret->f1 = 200;
    // set metadata to [("content-type", "text/plain")]
    ret->f2.len = 1;
    ret->f2.ptr = (component_tuple2_string_string_t *)malloc(1 * sizeof(component_tuple2_string_string_t));
    component_string_dup(&ret->f2.ptr[0].f0, "content-type");
    component_string_dup(&ret->f2.ptr[0].f1, "text/plain");

    return true;
}
