# Command-Line Help for `ordinaryd`

This document contains the help content for the `ordinaryd` command-line program.

**Command Overview:**

* [`ordinaryd`↴](#ordinaryd)
* [`ordinaryd init`↴](#ordinaryd-init)
* [`ordinaryd host`↴](#ordinaryd-host)
* [`ordinaryd app`↴](#ordinaryd-app)

## `ordinaryd`

Ordinary Server

**Usage:** `ordinaryd [OPTIONS] <COMMAND>`

###### **Subcommands:**

* `init` — initialize the environment for an Ordinary host server
* `host` — start the Ordinary Host server
* `app` — start an Ordinary Application server

###### **Options:**

* `--data-dir <DATA_DIR>` — specify the data directory

  Default value: `~/.ordinary`



## `ordinaryd init`

initialize the environment for an Ordinary host server

**Usage:** `ordinaryd init [OPTIONS] <DOMAIN>`

###### **Arguments:**

* `<DOMAIN>` — domain name for host endpoint

###### **Options:**

* `--password <PASSWORD>` — instance user password

  Default value: `password`
* `--mfa-stored` — store the MFA key locally instead of displaying a QR code

  Default value: `false`
* `--contacts <CONTACTS>` — contacts for the host domain cert provisioning
* `--base-app-domains <BASE_APP_DOMAINS>` — domains that apps can subdomain off of.

   i.e. when `example.com` is passed, `my.example.com` is considered a valid app domain.
* `--privileged-domains <PRIVILEGED_DOMAINS>` — list of applications that have access to API server level commands (i.e. API server invite token generation)

   currently intended to enable API server admins to set up a web-based registration portal.



## `ordinaryd host`

start the Ordinary Host server

**Usage:** `ordinaryd host [OPTIONS]`

###### **Options:**

* `-p`, `--project <PROJECT>` — path to app/host project directory

  Default value: `.`
* `--provision <PROVISION>` — what mode TLS certs should be provisioned in

  Default value: `self-signed`

  Possible values: `self-signed`, `staging`, `production`, `custom`

* `--https-port <HTTPS_PORT>` — specify HTTPS port for server
* `--http-port <HTTP_PORT>` — specify HTTP port for server
* `--insecure` — run without HTTPS

  Default value: `false`
* `--insecure-cookies` — run with insecure cookies

  Default value: `false`
* `--danger-dns-no-verify` — set to `true` to bypass verification of proxy domain and CNAME DNS TXT records.

   **IMPORTANT**: should ONLY be used for local development and testing.

  Default value: `false`
* `--dedicated-ports` — give each app its own port

  Default value: `false`
* `--openapi` — whether to expose the [OpenAPI](https://swagger.io/specification/) JSON at `/openapi`

   Note: this will automatically be turned on when `--swagger` is passed.

  Default value: `false`
* `--swagger` — whether to expose the [Swagger](https://swagger.io) docs at `/swagger`

  Default value: `false`



## `ordinaryd app`

start an Ordinary Application server

**Usage:** `ordinaryd app [OPTIONS]`

###### **Options:**

* `-p`, `--project <PROJECT>` — path to app/host project directory

  Default value: `.`
* `--provision <PROVISION>` — what mode TLS certs should be provisioned in

  Default value: `self-signed`

  Possible values: `self-signed`, `staging`, `production`, `custom`

* `--https-port <HTTPS_PORT>` — specify HTTPS port for server
* `--http-port <HTTP_PORT>` — specify HTTP port for server
* `--insecure` — run without HTTPS

  Default value: `false`
* `--insecure-cookies` — run with insecure cookies

  Default value: `false`
* `--danger-dns-no-verify` — set to `true` to bypass verification of proxy domain and CNAME DNS TXT records.

   **IMPORTANT**: should ONLY be used for local development and testing.

  Default value: `false`
* `--host <HOST>` — specify which host (defaults to the first in listed in `ordinary.json`)



<hr/>

<small><i>
    This document was generated automatically by
    <a href="https://crates.io/crates/clap-markdown"><code>clap-markdown</code></a>.
</i></small>
