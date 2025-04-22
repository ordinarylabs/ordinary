# Ordinary

## Initialization

Each admin server can be run with a dedicated environment context. You first initialize an environment to run the admin server off of.

You initialize an environment with an environment name (in the example below it's `my-admin-environment`) and a password for the root user.

```sh
cargo run -p ordinary init my-admin-environment mYpAsSWorD123!
```

After the above command is run, it will spit out a link that can be pasted into the browser to reveal the MFA QR code. Saving this code in an authenticator app will be necessary for logging in to the web-based admin console.

## Running

You can run an admin server by providing it with the environment name. The admin server starts up on port 8080 and serves the web-based admin console.

```sh
cargo run -p ordinary start my-admin-environment
```
