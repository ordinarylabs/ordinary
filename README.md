# Ordinary

Ordinary is a web-application framework, designed for composability though configuration.

Build your applications by stitching together Plugins, Templates, and Proxies configurations provided by the community, or build them custom for your own purposes.

Secure-by-default: authentication and authorization are built-in to the base unit of the framework architecture. 

With storage considered a first-class component, all Templates and Plugins have access to an integrated graph store which is embedded with your application; meaning low latency, and that you don't have to set up and maintain a separate database server.

Multi-node setup is a core design consideration, so sharding, replication, and load balancing are all managed by the framework; simply spin up a new node and register it with the cluster.

Monitoring as a first-class citizen also enables you to leverage a suite of pre-made fully-customizable dashboards to track events as they propagate throughout the system.

## Structure

```sh
## outline of concepts

| admin 💻
    | auth 🔒
    | monitors 📊
    | hosts many: apps 🕸️
    | serves one: admin client 💻

| admin client 💻
    | auth 🔒
    | template 📄
    | corresponds to one: admin 💻
    
| app 🌐
    | auth 🔒
    | storage 💾
        | streams 🎥
        | notifications 📢
    | extensions 🕸️
    | integrations 🔗
    | templates 📄
    | monitors 📊
    | imports many: plugins 🔌
    | serves one: app client 📱

| plugin 🔌
    | extensions 🕸️
    | integrations 🔗
    | templates 📄
    | monitors 📊
    | leverages storage 💾 from app 🌐
    | inherits auth 🔒 from app 🌐

| app client 📱
    | auth 🔒
    | e2ee 🔐
    | flags 🚩
    | themes 🎨
    | templates 📄
    | corresponds to one: app 🕸️
```

```sh
## hierarchy of concepts

admin 💻 > 
    auth 🔒
    monitor 📊
    app 🌐 >
        auth 🔒
        storage 💾 >
            stream 🎥
            notification 📢
        extension 🕸️
        integration 🔗
        template 📄
        monitor 📊
        plugin 🔌 >
            extension 🕸️
            integration 🔗
            template 📄
            monitor 📊

clients 📱/💻 >
    auth 🔒
    e2ee 🔐
    flag 🚩
    theme 🎨
    template 📄
```

## Admin

> Many apps on a single node; single app across many nodes.

The admin process facilitates the running of multiple apps on a single node, and peer connections to app instances on other nodes. It is started on a host machine and then exposes commands via an HTTP server.

## Apps

The app module contains the mechanisms for auth, storage, template processing, request proxying and plugin execution.

An app typically corresponds to one or more domains/subdomains, and runs as an HTTP server. Apps can be configured to be run as an async task, on a separate thread, or in a separate process.

## Plugins

Plugins are collections of extensions, integrations, templates and monitors, which make up a full feature or set of functionalities. i.e an e-commerce plugin would enable a developer to set up a customizable storefront and shopping cart experience for their application.

## Themes

Themes are just plain ol' CSS files.


## Clients

The clients for each application are served from the app server as a WebAssembly module. Inside the client module are all of the instructions for rendering your application-specific templates.

## Flags

Feature flags are dictated by the server and set for clients so that a changes to the application can be tested in smaller batch sizes before being rolled out to all users. Flags can be correlated to monitors to provide better insights into the impact of your changes.

## Auth

Password based authentication is supported for users, and permissions/access-controls are group based.

## Storage

The storage engine is a lightweight graph store (built with LMDB) designed for efficient querying/caching in the web application context. Row(item)-level permissions are supported, and managed via user/object group relationships. Compression, encryption and caching controls are configurable at the item and field levels.

## Notifications

Exposes an API that allows for easy sending of push notifications to a user over a WebSocket connection.

## Templates

Templates process the results of storage queries, plugin executions, and proxy responses to transform them such that they present a useful view to the consumer (HTML, CSS, JSON, etc.).

Templates can be configured to be processed on the server or the client (static pages can also be configured to be pre-processed so they're only evaluated at build time).

## Extensions

At there core Extensions are custom WebAssembly modules that can be used to define new functionality and extend the underlying capabilities of the application. Extensions can be written in Rust, C++, C, Zig, Go, Kotlin, C# and any other language that can be compiled to WebAssembly.

## Integrations

Integrations are designed to stand between a client, and web requests to 3rd party services. These proxies allow REST/gRPC/GraphQL requests to be defined as config, and parsed back into the compact template-consumable format.

## Monitoring

Application monitoring is event/behavior oriented, meaning that each time a user or application triggers a behavior that has been configured to be tracked, it is recorded as an event that can be observed by the application developer or admin.

## Encryption

Encryption is configurable at the entity/item level. Unencrypted, server-side encrypted and end-to-end encrypted are the top-level configuration options. If unencrypted, data is stored as-is, unmodified (this is useful for public/non-sensitive data). If server-side encrypted, the data is encrypted on the server, but the application owner and admin will have access to view the data, as they maintain the encryption key (server-side encryption can be configured to use AES256 or XChaCha8/12, but defaults to XChaCha20Poly1305). If E2EE is selected, data stored on the server is inaccessible to the application owner and admin, and can only be accessed by you or the person(s) you intend to share with (`libsignal` will be the default but `rgp` can be selected).
