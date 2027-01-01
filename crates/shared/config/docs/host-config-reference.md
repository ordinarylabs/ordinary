<!--
Copyright (C) 2026-2027 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

# `ordinaryd.json` Reference

## `OrdinaryHostConfig`

Config definition for an Ordinary API Instance

### `domain`



> string

domain name the `ordinaryd` instance will use.

i.e `api.example.com`.

### `contacts`



> array<string> | null

contacts used for Let's Encrypt certs

### `tls`

> (any of) [TlsConfig](#tlsconfig) | null

### `logging`

> (any of) [LoggingConfig](#loggingconfig) | null

### `metrics`

> (any of) [MetricsConfig](#metricsconfig) | null

### `http_port`



> integer | null

### `https_port`



> integer | null

### `oidc`



> array<[OidcProvider](#oidcprovider)> | null

### `console`



> boolean

whether to serve the web console

### `invite_token_link`



> string | null

link to the location where you are able to obtain an invite token

### `secrets`



> object | null

Secrets that can be used by OIDC or extensions.

### `extensions`



> array<[HostExtensionConfig](#hostextensionconfig)>

configuration for extensions

### `limits`

> [OrdinaryHostLimits](#ordinaryhostlimits)

limits for applications running on the host

## `TlsConfig`

### `source`

> [TlsSource](#tlssource)

### `protocols`



> array<[TlsAlpn](#tlsalpn)> | null

full list of ALPN protocol IDs: <https://www.iana.org/assignments/tls-extensiontype-values#alpn-protocol-ids>

not all are currently implemented, but can be added if an issue is opened: <https://codeberg.org/ordinarylabs/Ordinary/issues>

## `TlsSource`

> (one of)

> (enum) SelfSigned

> object

### `Acme`



> object

### `directory`

> [TlsAcmeDirectory](#tlsacmedirectory)

### `challenge`

> [TlsAcmeChallenge](#tlsacmechallenge)





> object

### `Secrets`



> object

### `key_name`



> string

### `cert_name`



> string





> object

### `FileSystem`



> object

### `key_path`



> string

### `cert_path`



> string





## `TlsAcmeDirectory`

> (one of)

> (enum) LetsEncrypt | LetsEncryptStaging

> object

### `Url`



> string



## `TlsAcmeChallenge`

> (one of)

<https://letsencrypt.org/docs/challenge-types/#tls-alpn-01>

> TlsAlpn01 (string)

## `TlsAlpn`



> string

> (enum) h2 | http/1.1

## `LoggingConfig`

### `client`

> (any of) [ClientLoggingConfig](#clientloggingconfig) | null

### `server`

> (any of) [ServerLoggingConfig](#serverloggingconfig) | null

## `ClientLoggingConfig`

### `min_delay`



> integer | null

bottom end of the delayed delivery range (seconds)

### `max_delay`



> integer | null

top end of delayed delivery range (seconds)

### `max_buffer`



> integer | null

max number of events to be buffered on the client
prior to flush.

### `max_batch`



> integer | null

sets the max number of events in a given request.

## `ServerLoggingConfig`

### `level`

> (any of) [LogLevel](#loglevel) | null

base log level for every component

### `sizes`



> boolean | null

whether storage and certain payload sizes are logged

### `stored`



> boolean | null

persists JSON formatted log lines to <data-dir>/logs/<domain>/

### `stored_ttl_hrs`



> integer | null

max period of time logs are stored

default: 72

### `stored_rotation_size`



> integer | null

max size (in bytes) per log file

default: 10,000,000

### `stored_rotation_mins`



> integer | null

max amount of time a log file is appended to
before being compressed and stored

default: 60

### `journald`



> boolean | null

logs events to `journald` (only works on Linux distros that use `systemd`)

### `stdio`



> boolean | null

logs events to stdio

### `stdio_fmt`

> (any of) [StdioLogFmt](#stdiologfmt) | null

how to format stdio logs

### `stdio_timing`



> boolean | null

whether span timing is logged

### `ips`



> boolean | null

whether to log incoming request IP addresses

### `headers`



> boolean | null

whether to log HTTP response/request headers

### `credentials`

> (any of) [RedactedHashAlg](#redactedhashalg) | null

whether and how HTTP credential headers should be
hashed or redacted.

### `timing`



> boolean | null

whether span timing should be logged.

## `LogLevel`



> string

> (enum) Error | Warn | Info | Debug | Trace

## `StdioLogFmt`



> string

> (enum) Concise | Pretty | Json

## `RedactedHashAlg`



> string

> (enum) None | Blake2 | Blake3

## `MetricsConfig`

### `port`



> integer | null

port that the `/metrics` endpoint will live

## `OidcProvider`

> (one of)

> object

### `Custom`



> object

### `provider`



> string

should be the provider's domain name. must be unique across
providers (if there are multiple).

### `display`



> string

display name (what will be shown on a button)

### `svg_icon`



> string | null

SVG icon that represents the linked provider

### `issuer_url`



> string

the issuer URL supplied by your OIDC/OAuth provider

### `client_id`



> string

the client ID supplied for your service by your OIDC/OAuth provider

### `client_secret`



> string | null

references which host secret to use for this provider's `client_secret`

### `use_port_for_redirect`



> boolean

will set the redirect URL to use `http(s)://127.0.0.1:{http_port|https_port}/oidc`
instead of `http(s)://{domain}/oidc` (should mostly be useful for testing)





## `Secret`

Mechanism for leveraging secrets.

### `source`

> [SecretSource](#secretsource)

Where to retrieve the secret from.

### `visibility`

> [SecretVisibility](#secretvisibility)

Where the secret is to be used.

## `SecretSource`

> (one of)

`Env` secrets are available to every tenant for a given
API server (when running in "multi" mode).

This is useful in scenarios where a provider running the API
server would like to expose convenient integrations with 3rd parties, for
which it only wants to maintain a single set of credentials.

`Env` secrets are also useful when you're running a standalone
application and do not need a more complicated secrets management
paradigm.

> Env (string)

`Stored` secrets are application scoped, and can be set
through an API server on which the application runs.

`Stored` secrets live in their own database and are only
accessible to components with permissions.

> Stored (string)

Where Ordinary will look for the secret.

## `SecretVisibility`



> string

> (enum) Oidc | Functions | Extensions | Tls

Where the secret is accessible from.

## `HostExtensionConfig`

Configuration parameters for Ordinary Extensions.

### `ffi`

> (any of) [FfiConfig](#fficonfig) | null

Foreign function interface config

### `ref`



> string | null

Refers to the extension config in another location

### `name`



> string | null

extension name. must be unique.

### `registry`



> string | null

include if you're implementing OR including an extension
from another host, registry or mirror.

when set to `"native"` it will attempt to resolve extensions
built into `ordinaryd`.

### `bindgen`

> (any of) [Bindgen](#bindgen) | null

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

### `toolchain`

> (any of) [LanguageToolchain](#languagetoolchain) | null

language for which the extension is built

### `build`



> array<array> | null

build scripts for ensuring the WebAssembly components
are composed properly at build time.

### `bin`



> string | null

path to the WASM component binary

### `ops`



> object | null

ops that the extension supports

### `variables`



> array<string> | null

List of build time environment variables.

### `secrets`



> array<string> | null

List of runtime secrets the extension can access.

### `cwd`



> string | null

Initial current working directory.

### `access`



> array<[ExtensionAccessPermission](#extensionaccesspermission)> | null

which host facilities this extension has access to.

### `apps`

> (any of) [AppsPermissions](#appspermissions) | null

controls access for apps. if not included, only
other host extensions may have access.

## `FfiConfig`

### `version`

> [FfiVersion](#ffiversion)

### `serialization`

> [FfiSerialization](#ffiserialization)

## `FfiVersion`



> string

> (enum) V1

## `FfiSerialization`



> string

> (enum) FlexBufferVector | Json

Input/output serialization for module and host functions.

## `Bindgen`



> string

> (enum) v1-rust

## `LanguageToolchain`

> (one of)

Function is written in the Rust programming language.

Templates using [Askama](https://askama.rs/en/stable/).

> rust (string)

Function is written in the C programming language.

> c (string)

Function is written in the Lua programming language.

> lua (string)

Function is written in JavaScript.

> js (string)

Function is written in TypeScript.

> ts (string)

Function is written in the Go programming language.

Templates using Go templates.

> go (string)

The language toolchain the function is built with.

## `ExtensionOperation`

### `id`



> integer

### `input`

> [Kind](#kind)

### `output`

> [Kind](#kind)

### `readonly`



> boolean | null

### `cache`

> (any of) [StoredCache](#storedcache) | null

Persistent result cache configuration for `readonly`
operations.

### `timeout`



> integer | null

Max duration for the action.

Unit: seconds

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

### `fmt`



> string | null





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
IO for functions/integrations and content definitions.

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

## `StoredCache`

Render caching policy.

IMPORTANT: Very experimental, may not work as described. `policy: Permanent` is currently
the most likely to behave correctly.

### `policy`

> [StoredCachePolicy](#storedcachepolicy)

### `compression`

> (any of) [CompressionAlgorithms](#compressionalgorithms) | null

Which compression results should be stored.

if empty or not provided, only `Uncompressed` is cached.

### `content_types`



> array<string> | null

Which data formats should be stored

If none is supplied, defaults are `text/html` and `application/json`

### `key_on`

> (any of) [KeyOn](#keyon) | null

### `max_size`



> integer | null

Upper limit on the cumulative size of all cached responses
for a given resource.

Unit: bytes

### `max_count`



> integer | null

Upper limit on the number of cached responses stored at
a given time, for a given resource.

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

> (enum) Uncompressed | Gzip | Brotli | Deflate | All

> object

### `Zstd`



> object

### `level`



> integer





Compression algorithms

## `KeyOn`

### `path_params`



> array<string> | null

which params from the `path` to key on.

i.e `/some/path/{key_on_me}` OR `/some/path/{*key_on_me}`
would use `{ "path_params": ["key_on_me"] }`

### `query_keys`



> array<string> | null

which keys from the `query` to key on.

i.e `?some=123`
`{ "query_keys": ["some"] }`

### `body_hash`



> boolean | null

whether to key on a hash of the incoming
request body.

### `etag`



> boolean | null

whether to check/store the `ETag` before everything else.

defaults to `true` if not passed.

## `ExtensionAccessPermission`

> (one of)

allows extension to print to host's `stdout`

> Stdout (string)

allows extension to print to host's `stderr`

> Stderr (string)

allows for sharing network with the host

> Network (string)

> object

allows connection to a specific TCP socket

### `TcpSocket`



> string

addr must parse to a Rust `std::net::SocketAddr`.
i.e. `127.0.0.1:8080`



> object

allows connection to a specific UDP socket

### `UdpSocket`



> string

addr must parse to a Rust `std::net::SocketAddr`.
i.e. `127.0.0.1:8080`



> object

allows access to directories

### `DirectoryMapping`



> array



## `AppsPermissions`

### `allow`



> array<string> | null

apps that are explicitly allowed to call ops on this extension.

if list includes `"*"` all apps not explicitly disallowed will have access.

### `deny`



> array<string> | null

apps that are explicitly disallowed to call ops on this extension.

## `OrdinaryHostLimits`

### `app_domains`



> array<string>

### `privileged_domains`



> array<string>

### `tls`

> [TlsLimits](#tlslimits)

### `proxy`

> [ProxyLimits](#proxylimits)

### `middleware`

> [MiddlewareLimits](#middlewarelimits)

### `function`

> [FunctionLimits](#functionlimits)

### `auth`

> [AuthLimits](#authlimits)

### `monitor`

> [MonitorLimits](#monitorlimits)

### `storage`

> [StorageLimits](#storagelimits)

## `TlsLimits`

### `source`



> array<[Source](#source)>

## `Source`



> string

> (enum) Acme | Secrets | FileSystem | SelfSigned

where the application secrets can be stored/retrieved from

## `ProxyLimits`

### `count`



> integer

max number of proxies per application.

### `disallowed_targets`



> array<string>

a list of any internal or external target
regexes that should be disallowed.

## `MiddlewareLimits`

### `count`



> integer

max number of proxies per application.

### `disallowed_endpoints`



> array<string>

a list of any internal or external target
regexes that should be disallowed.

## `FunctionLimits`

### `count`



> integer

Max number of functions per app.

### `max_timeout`



> integer

Function request timeout.

Unit: seconds.

## `AuthLimits`



> object

## `MonitorLimits`



> object

## `StorageLimits`

### `max_storage`



> integer

Maximum total storage for all apps and api.

Unit: bytes.

Default: 10 GB

### `max_app_storage`



> integer

Maximum per-app storage.

Unit: bytes.

Default: 50 MB

### `assets`

> [AssetsLimits](#assetslimits)

### `artifact`

> [ArtifactLimits](#artifactlimits)

### `cache`

> [CacheLimits](#cachelimits)

### `database`

> [DatabaseLimits](#databaselimits)

### `secrets`

> [SecretsLimits](#secretslimits)

## `AssetsLimits`

### `allowed_extensions`



> array<string>

Allowed extensions

### `max_store_size`



> integer

Limit on total storage for all assets within an app
(bytes).

### `max_asset_size`



> integer

Limit on individual asset size (bytes).

## `ArtifactLimits`

### `max_store_size`



> integer

### `max_artifact_size`



> integer

## `CacheLimits`

### `max_size_range`



> array

### `max_count_range`



> array

## `DatabaseLimits`

### `max_model_definitions`



> integer

### `max_model_fields`



> integer

### `max_item_size`



> integer

### `max_field_size`



> integer

## `SecretsLimits`

### `max_count`



> integer

### `max_size`



> integer

<hr/>

_This document was generated automatically for structs defined in the [`ordinary-config`](https://docs.rs/ordinary-config/latest/ordinary_config/) crate._