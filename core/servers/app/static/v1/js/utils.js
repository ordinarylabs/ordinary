// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

export function base64encode(value) {
    return value.toBase64({
        omitPadding: true,
        alphabet: "base64url"
    });
}

export function base64decode(value) {
    return Uint8Array.fromBase64(value, {
        alphabet: "base64url",
    });
}

export async function compress(value, mime) {
    const blob = new Blob([value], {type: mime});

    const deflate = await (new Response(blob.stream().pipeThrough(
        new CompressionStream('deflate'),
    ))).bytes();

    return ['deflate', deflate];
}

export function decompress(value, mime, compression) {
    const blob = new Blob([value], {type: mime});

    return (new Response(blob.stream().pipeThrough(
        new DecompressionStream(compression),
    )));
}