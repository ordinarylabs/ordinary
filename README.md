# Ordinary

Repository for the Ordinary Framework and related tooling.

## Premise

The Ordinary Framework functions much like a 'Web Operating System' in that it exposes the surface area necessary to run multiple networked applications, which themselves can be run across multiple physical devices, establishing the locations in which many plugins can be executed and from which many documents/templates can be served.

### Kernel

The Ordinary Kernel is where all of the server management happens. What runs on those servers is not interesting to the Kernel, only that the application servers are running as they have been configured to. Baked into the Kernel will be all of the interesting information for balancing the distribution of data/requests across nodes, but we're starting with single-node for now.

### Applications

Applications can be run across many servers, but are the logical entity that an external customer interacts with. Using a configuration tool and/or file (`Ordinary.toml`), an application owner defines a set of variables: entities, relationships, plugins, themes, and overrides for any/all the aforementioned configurable items.

### Servers

The server is where/how the application actually runs. For the first pass we're using `axum` and using HTTP in some really bizarre ways for certain categories of application requests. Servers are responsible for invoking auth, storage, and plugin operations, as well as serving templates/documents.

### Auth

Auth is primarily token based, but uses an augmented password-authenticated key exchange protocol ([`OPAQUE-ke`](https://github.com/facebook/opaque-ke)) to facilitate secure transmission of a generated refresh token. The particular APAKE being used, allows for an end user to experience the typical "I enter my password" flow, while also never having to transmit the password to the server for authentication.

*Support for MFA will need to be added before primetime.

Authorization is happens within the storage layer, and when generating access tokens for a given refresh token. A group permission model is used for access to records which share a relationship to a given user's group(s).

### Storage

The storage engine is built on top of LMDB, and should be fairly fast. The core idea behind the storage engine is that a tree-like structure better supports the way in which data is accessed as a user traverses the web (whether that be the web of data within a single app, or across "The Web" as in the whole of the internet). 

Most of the time we only need to know about where we are (the page we're on and the data that's already been queried and is presented right in front of us), where we've been (the address for the most recent set of interesting information that led us to this point), and where we could possibly go (the set of links to all of the places that are potentially in front of us).

With that in mind: organizing data by direction and dependency (a graph/tree) makes a lot more sense than organizing by type/shape/kind.

The tree structure also unlocks some interesting optimizations for efficient data distribution across nodes, prefetching, caching, etc.

### Templates

...

### Plugins

Plugins are there to empower an application owner passed the capabilities that are provided by storage and templating. Plugins are written to target WebAssembly, that can be executed either by the browser or an application server. Plugins can make calls to the storage engine, with their own set of unique permissions, and the permissions of the user access token they're called with. Plugins also have access to their own dedicated key/value store (also LMDB), and the ability to make HTTP calls out to external services for situations where an application owner might want to connect to a payment provider or any other kind of external vendor.

Plugins can be written for the purpose of extending functionality provided by Ordinary Framework, integrating with 3rd parties, or creating entirely new features that can be shared with other app owners.

Plugins can output the template consumable format as a `Vec<u8>`, or anything else serialized to a `Vec<u8>`.

### Monitoring

...
