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
    | serves many: app clients 📱

| app client 📱
    | auth 🔒
    | e2ee 🔐
    | templates 📄
    | corresponds to one: app 🕸️
```

### Admin

The admin process facilitates the running of multiple apps on a single node, and peer connections to app instances on other nodes.

The admin process is started on a host machine and then exposes interactions via an HTTP server.

### Apps

The app module contains the mechanisms for auth, storage, template processing and plugin execution.

An app typically corresponds to one or more domains/subdomains, and runs as an HTTP server.

### Auth

Password based authentication is supported for users, and permissions/access-controls are group based.

### Storage

The storage engine is lightweight and designed for efficient querying/caching in the web application context. Row(object)-level permissions are supported, and managed via user/object group relationships.

### Templates

Templates process the results of storage queries, plugins and are used to present a useful view to the user.

### Clients

...

### End-to-end Encryption

...

### Plugins

Plugins are functions compiled to WASM that have access to the host app's storage engine and can call out to 3rd party services.

### Proxies

...

### Monitoring

Application monitoring is event/behavior oriented, meaning that each time a user or application triggers a behavior that has been configured to be tracked, it is recorded as an event that can be observed by the application developer or admin.
