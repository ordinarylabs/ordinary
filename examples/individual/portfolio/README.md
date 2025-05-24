# Static Portfolio

This is an example for creating a static portfolio in the Ordinary ecosystem.

## Install Tools

```sh
cargo install ordinary
```

## Build

```sh
ordinary build ./examples/individual/portfolio
```

## Preview

```sh
ordinary preview ./examples/individual/portfolio
```

## Download Static Files

With the `preview` running:

```sh
ordinary download ./examples/individual/portfolio http://localhost:8081 ./out
```