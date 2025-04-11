# Kernel

When you start the kernel, you log in and create the "root" user. The kernel spins up a server that exposes endpoints to start running "apps" from. When you start an app, you give it the Ordinary.toml config in the request. The kernel process the config and spins up the app. You can also issue other commands to the kernel to stop the running apps, list the running apps, check monitors for the system and all sub apps, etc. The kernel doesn't connect to other kernels, but facilitates multi-instance-app connection and orchestration.

To get the kernel ready, the `auth` (or `cbwaw`) library will need to expose its own struct with password storage/user management. Permissions will be implemented in the kernel, separate from the way permissions are implemented in storage.

Groups should be managed in auth as well. How groups are leveraged in storage and kernel is different, but the group concept should be owned by auth.

## Development

```
cargo run -p ordinary start
```
