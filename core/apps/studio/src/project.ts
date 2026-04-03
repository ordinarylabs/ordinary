// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {createContext} from "svelte";

import type {ContentObject, Field, OrdinaryConfig} from "./types";
import {deleteContentObj, editContentDef, editContentObj, newContentObj, newContentDef} from "./bridge";

export class Project {
    path: string;
    config: OrdinaryConfig;
    port: number;

    constructor(
        path: string,
        config: OrdinaryConfig,
        port: number
    ) {
        this.path = path;
        this.config = config;
        this.port = port;
    }

    async newContentDef(
        name: string,
        fields: Field[]
    ) {
        return await newContentDef(this.path, name, fields);
    }

    async editContentDef(
        idx: number,
        name: string,
        fields: Field[]
    ) {
        return await editContentDef(this.path, idx, name, fields);
    }

    async newContentObj(object: ContentObject) {
        await newContentObj(this.path, object);
    }

    async editContentObj(object: ContentObject) {
        await editContentObj(this.path, object);
    }

    async deleteContentObj(instanceOf: string, uuid: string) {
        await deleteContentObj(this.path, instanceOf, uuid);
    }
}

export const [getProjectContext, setProjectContext] = createContext<{ project: Project | null }>();