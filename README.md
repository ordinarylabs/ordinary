# Ordinary

Repository for the Ordinary Framework and related tooling.

## Premise

Many apps on a single node; single app across many nodes.

Distributable graph storage with a data structure purpose-built to feed templates and plugins.

```sh
| admin 💻
    | auth 🔒
    | monitor 📊
    | hosts many: apps 🕸️
    | serves one: admin client 💻

| admin client 💻
    | auth 🔒
    | template 📄
    | corresponds to one: admin 💻
    
| app 🕸️
    | auth 🔒
    | storage 💾
    | plugins 🔌
    | proxies 🌐
    | templates 📄
    | monitor 📊
    | serves one: app client 📱

| app client 📱
    | auth 🔒
    | e2ee 🔐
    | templates 📄
    | corresponds to one: app 🕸️
```

### Admin

The admin process facilitates the running of multiple apps on a single node, and peer connections to app instances on other nodes. It is started on a host machine and then exposes commands via an HTTP server.

### Apps

The app module contains the mechanisms for auth, storage, template processing, request proxying and plugin execution.

An app typically corresponds to one or more domains/subdomains, and runs as an HTTP server. Apps can be configured to be run as an async task, on a separate thread, or in a separate process.

### Auth

Password based authentication is supported for users, and permissions/access-controls are group based.

### Storage

The storage engine is lightweight and designed for efficient querying/caching in the web application context. Row(object)-level permissions are supported, and managed via user/object group relationships.

### Templates

Templates process the results of storage queries, plugins, proxies and are used to present a useful view to the user.

Templates can be configured to be processed on the server or the client (static pages can also be configured to be pre-processed).

### Client

The clients for each application are served from the app server as a WebAssembly module. Inside the client module are all of the instructions for rendering your application-specific templates.

### Encryption

Encryption is configurable at the entity/item level. Unencrypted, server-side encrypted and end-to-end encrypted are the top-level configuration options. If unencrypted, data is stored as-is, unmodified (this is useful for public/non-sensitive data). If server-side encrypted, the data is encrypted on the server, but the application owner and admin will have access to view the data, as they maintain the encryption key (server-side encryption can be configured to use AES256 or XChaCha8/12, but defaults to XChaCha20Poly1305). If E2EE is selected, data stored on the server is inaccessible to the application owner and admin, and can only be accessed by you or the person(s) you intend to share with (`libsignal` will be the default but `rgp` can be selected).

### Plugins

Plugins are functions compiled to WASM that have access to the host app's storage engine and can call out to 3rd party services.

### Proxies

Proxies are designed to stand between a client, and web requests to 3rd party services. These proxies allow REST/gRPC/GraphQL requests to be defined as config, and parsed back into the compact template-consumable format.

### Monitoring

Application monitoring is event/behavior oriented, meaning that each time a user or application triggers a behavior that has been configured to be tracked, it is recorded as an event that can be observed by the application developer or admin.
