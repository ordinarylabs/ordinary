# ordinary

Welcome to your Ordinary App.

## Build

```sh
ordinary app build -vf
```

## Start

```sh
ordinary app start --log-headers
```

## Test the Function

```sh
curl -d "hello friend" http://localhost:8443/echo -v --header "Accept: text/html"
```

## CLI Documentation

```sh
ordinary --help
```

See: [docs/cli-reference.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/apps/cli/docs/cli-reference.md).

## CLI Completions

Add this line to your `.zshrc`, `.bashrc`, etc. to gain support for dynamic tab completions.

```sh
## ~/.bashrc
eval "$(COMPLETE='bash' ordinary)"

## ~/.zshrc
eval "$(COMPLETE='zsh' ordinary)"
```

See: [clap_complete](https://docs.rs/clap_complete/latest/clap_complete/env/index.html).