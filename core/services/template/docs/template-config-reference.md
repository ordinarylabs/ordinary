<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# `template.json` Reference

## `TemplateConfig`

Template configuration for Ordinary Applications.

### `ffi`

> (any of) [TemplateFfi](#templateffi) | null

Foreign function interface config

### `ref`



> string | null

Refers to the template config in another location

### `managed`

> (any of) [ManagedTemplate](#managedtemplate) | null

Language + Engine for basic templating

If unset, template is in "ejected" state and
self-managed by user.

### `idx`



> integer | null

Unique index for template.

### `name`



> string | null

Template's name.

### `mime`



> string | null

Used as the `content-type` header for HTTP responses.
Validated against file extension (if `path` is present).

### `minify`



> boolean | null

Specifies whether the content in the file should
be "minified"/have whitespace removed.

### `build`



> array<array> | null

build scripts for ensuring the WebAssembly components
are composed properly at build time.

### `bin`



> string | null

path to the WASM component binary

### `bindgen`

> (any of) [BindgenLang](#bindgenlang) | null

which language the input binding WebAssembly
Component should be compiled _from_.

Note: because the bindings are compiled _to_
a WebAssembly Component, with a companion WIT
file, the resulting bindings can be used by any
language that has WIT support.

i.e. bindings compiled from Rust can be plugged
into a Golang WebAssembly component.

**Important**: if your FFI serialization format
is JSON, or you are comfortable writing your own
`FlexBuffer` vector accessors it is not necessary
to generate the bindings (other than for reference
in the `FlexBuffer` vector accessing case).

### `path`



> string | null

Relative path to the template file

### `route`



> string | null

The route used in the HTTP server to serve this template.
Can use segments to bind to properties on models or content

### `protected`

> (any of) [Check](#check) | null

What to check the token fields against. If left blank, route is considered public.

### `cache`

> (any of) [TemplateCache](#templatecache) | null

Used to specify the cache policy for this template.

### `csp`

> (any of) [HttpCsp](#httpcsp) | null

HTTP Content Security Policy configuration.

<https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CSP>

"Base" defaults to `default-src 'self';` and tacks on SHA-256 integrity
hashes for all inlined scripts and styles (generated at build time) to
`script-src 'self' sha256-b64` and `style-src 'self' sha256-b64`, respectively.

`https:` is used when not running in `--insecure` mode.

### `cors`

> (any of) [HttpCors](#httpcors) | null

### `timeout`



> integer | null

Max duration for the template.

Unit: seconds

### `fields`



> array<[TemplateField](#templatefield)> | null

Used for template-specific variables that don't need to be shared
beyond the scope of the given template, and don't warrant a content
object.

### `globals`



> array<string> | null

List of global variables to be included with the compiled template
binary. Globals are excluded by default and have to be explicitly
listed in the globals to be accessed from the template.

### `flags`



> array<[TemplateFlagRef](#templateflagref)> | null

List of flags to be referenced by the template.

### `models`



> array<[TemplateRef](#templateref)> | null

List of models and what fields the template needs from the models.
This is effectively a query definition.

### `content`



> array<[TemplateRef](#templateref)> | null

List of content definitions and the content definition fields
that this template will use.

### `actions`



> array<string> | null

Specifies which actions this template is intended to trigger.

Has no effect at runtime, is only useful for tooling.

### `wasm_opt`

> (any of) [WasmOpt](#wasmopt) | null

only supported for wasip1 and V1 templates.

### `variables`



> array<string> | null

List of build time environment variables to be
replaced directly in the template string.

format in template: `{{ YOUR_VAR }}`

### `middlewares`



> array<string> | null

list of names of middleware to include for this template

## `TemplateFfi`

### `version`

> [TemplateFfiVersion](#templateffiversion)

### `serialization`

> [TemplateFfiSerialization](#templateffiserialization)

## `TemplateFfiVersion`



> string

> (enum) V1 | V2

## `TemplateFfiSerialization`

> (one of)

> (enum) FlexBufferVector

only supported for V2 and up

> Json (string)

Input serialization format. Output is always an array of bytes.

## `ManagedTemplate`



> string

> (enum) rust-askama

## `BindgenLang`



> string

> (enum) rust

## `Check`



> object

## `TemplateCache`

### `stored`

> (any of) [StoredCache](#storedcache) | null

### `http`

> (any of) [HttpCache](#httpcache) | null

## `StoredCache`

Render caching policy.

IMPORTANT: Very experimental, may not work as described. `policy: Permanent` is currently
the most likely to behave correctly.

### `policy`

> [StoredCachePolicy](#storedcachepolicy)

### `compression`

> (any of) [CompressionAlgorithms](#compressionalgorithms) | null

Which compression formats should be stored

### `max_ttl`



> integer | null

Upper limit on total time a cached item can be stored

Unit: seconds

### `hit_ttl`



> integer | null

Compared with time since last hit.

Unit: seconds

### `max_size`



> integer | null

Upper limit on the cumulative size of all cached responses
for a given template.

Unit: bytes

### `max_count`



> integer | null

Upper limit on the number of cached responses stored at
a given time, for a given template.

### `frequency_window`



> integer | null

How long an LFU "hit" tick is valid for

Unit: seconds

### `clean_interval`



> array | null

Rate at which the cache is cleaned based on other rules.

Option<(min, max)>

### `evict_on_dependency_change`



> boolean | null

Whether a cached item should also track the of models and content
which it depends on, and evict when they are modified.

## `StoredCachePolicy`

> (one of)

No eviction on clean or write. Constrained only by overall storage limit or `max_size`
(if set). Will only be evicted if dependencies change and `evict_on_dependency_change`
is set.

> Permanent (string)

uses the [`quick_cache`](https://crates.io/crates/quick_cache) library

> QuickCache (string)

## `CompressionAlgorithms`



> array<[CompressionAlgorithm](#compressionalgorithm)>

## `CompressionAlgorithm`

> (one of)

> (enum) All | Gzip | Brotli | Deflate

> object

### `Zstd`



> object

### `level`



> integer





Compression algorithms

## `HttpCache`

### `cache_control`

> (any of) [HttpCacheControl](#httpcachecontrol) | null

### `expires`



> integer | null

Corresponds to the HTTP Expires header.
<https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Expires>

Unit: seconds.

### `etag`

> (any of) [HttpEtag](#httpetag) | null

## `HttpCacheControl`

HTTP Cache-Control.
See: <https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cache-Control>

### `max_age`



> integer | null

### `s_maxage`



> integer | null

### `no_cache`



> boolean | null

### `no_store`



> boolean | null

### `no_transform`



> boolean | null

### `must_revalidate`



> boolean | null

### `proxy_revalidate`



> boolean | null

### `private`



> boolean | null

### `public`



> boolean | null

### `immutable`



> boolean | null

### `stale_while_revalidate`



> boolean | null

### `stale_if_error`



> boolean | null

## `HttpEtag`

HTTP Cache-Control.
See: <https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cache-Control>

### `alg`

> (any of) [HttpEtagAlgorithm](#httpetagalgorithm) | null

## `HttpEtagAlgorithm`

> (one of)

> (enum) AHash | Rustc | Blake3 | Foldhash

> object

### `XXH3`

> [XXH3Variation](#xxh3variation)



Hashing algorithm options for generating etags.

`AHash` is the default if none is selected.

## `XXH3Variation`



> string

> (enum) Bit64 | Bit128

## `HttpCsp`

### `default_src`



> string | null

defaults to `'self'` (`default-src ` does not need to be included)

### `script_src`



> string | null

defaults to unset unless inline hashes are included,
in which case the directive will start with `'self'` (`script-src ` does not need to be included).

### `style_src`



> string | null

defaults to unset unless inline hashes are included,
in which case the directive will start with `'self'` (`style-src ` does not need to be included).

### `font_src`



> string | null

defaults to unset.

(`font-src ` does not need to be included).

### `img_src`



> string | null

defaults to unset.

(`img-src ` does not need to be included).

### `frame_src`



> string | null

defaults to unset.

(`frame-src ` does not need to be included).

### `include_inline_hashes`



> boolean | null

defaults to `true`.

## `HttpCors`

### `allow_credentials`



> boolean | null

### `allow_headers`

> (any of) [HttpCorsAllowHeaders](#httpcorsallowheaders) | null

### `max_age`



> integer | null

unit: Seconds

### `allow_methods`

> (any of) [HttpCorsAllowMethods](#httpcorsallowmethods) | null

### `allow_origin`

> (any of) [HttpCorsAllowOrigin](#httpcorsalloworigin) | null

### `expose_headers`

> (any of) [HttpCorsExposeHeaders](#httpcorsexposeheaders) | null

### `allow_private_network`



> boolean | null

## `HttpCorsAllowHeaders`

> (one of)

> (enum) Any

> object

<https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Access-Control-Allow-Headers>

### `Headers`



> array<string>



## `HttpCorsAllowMethods`

> (one of)

> (enum) Any

> object

<https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Access-Control-Allow-Methods>

### `Methods`



> array<string>



## `HttpCorsAllowOrigin`

> (one of)

> (enum) Any

> object

<https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Access-Control-Allow-Origin>

### `Origins`



> array<string>



## `HttpCorsExposeHeaders`

> (one of)

> (enum) Any

> object

<https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/Access-Control-Expose-Headers>

### `Headers`



> array<string>



## `TemplateField`

Field used within the scope of a single template.

### `name`



> string

Field name

### `kind`

> [Kind](#kind)

Specifies the type of the value.

### `value`



JSON value for template field.

## `Kind`

> (one of)

> object

In the case of one-to-many the deletion of the
parent reference causes a cascading delete (i.e if you have a user, chat, message
relationship structure, deletion of the user or the chat automatically
deletes messages owned by either).

References must always be bidirectionally defined.

### `Ref`



> object

### `model`



> string

name of model you're referencing.

### `field`



> string

name of the field on the model.

### `many`



> boolean | null

whether you have many of the referenced model.





null/void/undefined/None

> Void (string)

boolean/true/false

> Bool (string)

integers between

> I8 (string)

integers between

> U8 (string)

integers between

> I16 (string)

integers between

> U16 (string)

integers between

> I32 (string)

integers between

> U32 (string)

integers between

> I64 (string)

integers between

> U64 (string)

floats between

> F32 (string)

floats between

> F64 (string)

universal unique identifiers. 16 bytes
or 36 characters.

> Uuid (string)

must be a valid URL

> Url (string)

> object

unix timestamp

### `Timestamp`



> object

### `unit`

> [TimeUnit](#timeunit)





array of bytes.

> Blob (string)

text/string/characters.

> String (string)

JSON formatted string.

> Json (string)

Markdown formatted string

> Markdown (string)

> object

array of values.

### `List`



> object

### `kind`

> [Kind](#kind)

the type for the values stored in the list.





> object

Select from a list of options. Stored as its u8 index value.

### `Enum`



> object

### `name`



> string

### `opts`



> array<[EnumOpt](#enumopt)>





> object

complex kind with its own name and subfields.

### `Object`



> object

### `name`



> string

the object definition's name.

### `fields`



> array<[Field](#field)>

nested subfields.





Defines the types recognized by this framework.

## `TimeUnit`



> string

> (enum) Seconds

## `EnumOpt`

### `idx`



> integer

### `name`



> string

## `Field`

Fields are used to describe properties on a model,
IO for actions/integrations and content definitions.

### `idx`



> integer

The index used for compact, vector based serialization.
The index is preserved even if the property name changes.
Each field must be assigned an index value from 0-255, with
no gaps (i.e. cannot go from 2 to 4 without also having a field
with an index of 3).

### `name`



> string

this is the name that is used when accessing a property in a template
and will be the name that is used in the JSON serialized format.

### `kind`

> [Kind](#kind)

the "kind" represents the type of the value that will
be stored or sent.

### `indexed`



> boolean | null

Used for models and content definitions. Determines whether
you can access an object/item by this property. All items
have are automatically stored ID that can be used for look
up if no properties are indexed.

Note: `indexed` fields also have a uniqueness constraint.

!! Important: only `String`, `Uuid` and `Url` kinds can be indexed

### `queryable`



> boolean | null

Specifies whether field can be queried via Gte/Gt, Lte/Lt, Eq and `BeginsWith`.

!! Important: only `Bool`, `String`, `Url`, `Uuid`, `Timestamp`, `U8/16/32/64`, `I8/16/32/64`,
!! and `F32/64` kinds can be made queryable.

### `searchable`



> boolean | null

Specifies whether the field can be searched by any value of the same kind.

### `mapping`



> string | null

Used for integrations, so that a property on the external
resource's response can be renamed.

### `doc`



> string | null

Optional message to hint to the user
in an editor.

### `compressed`



> boolean | null

Compresses the value of the field using the Zstd compression algorithm (level 4).

Note: at some point in the future, compression levels and compression algorithm
selection will be configurable.

### `encrypted`



> boolean | null

Encrypts the field using `XChaCha20Poly1305`.

Note: The storage encryption key is stored on the same
server as the data it's encrypting; anyone with full access
to the server. This is mostly useful for protecting
sensitive data in backups (assuming the key isn't stored with the
backup), and can potentially limit exposure in partial-access context
stemming from a misconfiguration or a mistake in a multi-tenant scenario
(i.e. for whatever reason tenant A's database contents is moved to tenant B's
directory, without the keys also being shifted over).

!! Important: this is not currently intended for storing *any* meaningfully
!! sensitive data (e.g. SSNs, credit card numbers, passwords, encryption keys, etc.)
!! use (or don't) at your own risk.

## `TemplateFlagRef`

Server flags can only be used in templates whose cache is
set to "Never".

### `idx`



> integer

Specifies the index position for the referenced
data. Index must be unique across flags, data models and
content definitions.

### `name`



> string

Name of the flag.

## `TemplateRef`

How templates reference Content Definitions
and Data Models, and the specific fields it
wants to include.

### `idx`



> integer

Specifies the index position for the referenced
data. Index must be unique across flags, params, data models and
content definitions.

### `name`



> string

Name of the model or content definition.

### `all`



> string | null

for requesting all top-level content items

note: only supported for content. models use relationships.

### `predicate`



> array<array> | null

Wires up the request parts (token claims, path segments, query string params)
to the content or model that is being referenced.

```jsonc
{
    // route segment
    "predicate": [["content_field_name", { "Segment": { "name": "route_segment" } }]]
}
```

Is ignored when `all` is set for content.

### `fields`



> array<[TemplateRefField](#templatereffield)> | null

Which fields to include.

*Note:* If not specified will request all fields.

## `TemplateRefFieldBind`

> (one of)

> object

Bind this property to a token claim field.

### `Token`



> object

### `field`



> string

Name of the token claims field that this model/content
property should bind to.

(i.e "account" if you'd like to have an "/account" route
that interprets the request based on the logged-in user's
token claims/fields).

### `expression`

> (any of) [QueryExpression](#queryexpression) | null

Include if this property is queryable.





> object

Bind this property to a route segment (i.e /{something})

### `Segment`



> object

### `name`



> string

Specifies the name of the route segment that this property is binding to.

### `expression`

> (any of) [QueryExpression](#queryexpression) | null

Include if this property is queryable.





> object

Bind this property to a route segment (i.e /{something})

### `Param`



> object

### `key`



> string

Specifies the key of the query string param that this property is binding to.

### `expression`

> (any of) [QueryExpression](#queryexpression) | null

Include if this property is queryable.





Binding options for template field refs.

## `QueryExpression`



> string

> (enum) Gte | Gt | Lte | Lt | Eq | BeginsWith

Query expression to be used in template bindings.

## `TemplateRefField`

Declaration for which fields from a content definition
or data model to include.

### `idx`



> integer

Specifies index for reference field. Index
must be unique across fields for a given reference.

### `name`



> string

Name of field to be included.

### `bind`

> (any of) [TemplateRefFieldBind](#templatereffieldbind) | null

Option to bind this field's value to a route
segment, querystring parameter or token field.

**IMPORTANT:** this property is being deprecated.
Switch to using the `TemplateRef::predicate` config
field, instead.

### `fields`



> array<[TemplateRefField](#templatereffield)> | null

List of any nested subfields to include for this field.

## `WasmOpt`



> string

> (enum) Size | SizeAggressive | Level0 | Level1 | Level2 | Level3 | Level4

Corresponds to <https://docs.rs/wasm-opt/latest/wasm_opt/struct.OptimizationOptions.html#impl-OptimizationOptions>.

Certain levels may not work with `wasmtime`/`cranelift`.

<hr/>

_This document was generated automatically for structs defined in the [`ordinary-config`](https://docs.rs/ordinary-config/latest/ordinary_config/) crate._