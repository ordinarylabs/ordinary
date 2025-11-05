#!/bin/sh

docker build -t ordinaryd .

docker run -p 8080:80 -v ./examples/static:/ordinaryd/project:ro ordinaryd