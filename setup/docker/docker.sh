#!/bin/sh

docker build -t ordinaryd .

docker run -p 8080:80 -v ./ordinary.so:/ordinaryd/project:ro ordinaryd