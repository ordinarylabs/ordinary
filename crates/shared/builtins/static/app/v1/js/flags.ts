// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import {getSchema} from "./core";

export async function getFlag(flagName: string): Promise<string> {
    const FLAG = `ORDINARY_FLAG_${flagName.toUpperCase()}`;
    const flag = localStorage.getItem(FLAG);

    if (!flag) {
        const schema = await getSchema();

        if (schema.flags?.length) {
            for (let i = 0; i < schema.flags.length; i += 1) {
                const flag = schema.flags[i];

                if (flag.name === flagName) {
                    const select = Math.floor(Math.random() * 101);

                    let acc = 0;

                    for (let j = 0; j < flag.options.length; j += 1) {
                        const option = flag.options[j];

                        acc += option.percentage;

                        if (acc >= select) {
                            localStorage.setItem(FLAG, option.name);
                            return option.name;
                        }
                    }
                }
            }
        }
    }

    return flag as string;
}

export async function getFlags() {
    const schema = await getSchema();
    const flags: Record<string, string> = {};

    if (schema.flags?.length) {
        for (let i = 0; i < schema.flags.length; i += 1) {
            const name = schema.flags[i].name;


            flags[name] = await getFlag(name);
        }
    }

    return flags;
}