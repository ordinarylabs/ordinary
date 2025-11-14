<script lang="ts">
    import {
        installJsToolchain,
        installOrdinaryCli,
        installOrdinaryd,
        installRustToolchain,
        installWasmBindgenCli,
        installWasmOpt,
    } from "../../bridge";
    import type { ActionLang, HostComponent } from "../../types";
    import JavaScript from "../icons/JavaScript.svelte";
    import Question from "../icons/Question.svelte";
    import Rust from "../icons/Rust.svelte";

    let {
        language,
        component,
        onclose,
    }: {
        language?: ActionLang;
        component?: HostComponent;
        onclose: () => void;
    } = $props();

    let isLoading = $state({ loading: false });

    async function install() {
        isLoading.loading = true;

        if (language) {
            switch (language) {
                case "Rust": {
                    await installRustToolchain();
                    break;
                }
                case "JavaScript": {
                    await installJsToolchain();
                    break;
                }
                default:
                    break;
            }
        }

        if (component) {
            if (component.includes("wasm-bindgen-")) {
                await installWasmBindgenCli();
            }
            if (component.includes("wasm-opt-")) {
                await installWasmOpt();
            }
            if (component.includes("ordinary-")) {
                await installOrdinaryCli();
            }
            if (component.includes("ordinaryd-")) {
                await installOrdinaryd();
            }
        }

        isLoading.loading = false;
        onclose();
    }
</script>

<section>
    <span>
        <h4>
            {#if language}
                {#if language == "Rust"}
                    <Rust />
                {:else if language == "JavaScript"}
                    <JavaScript />
                {/if}
                {language}
            {/if}

            {#if component}
                {component}
            {/if}
        </h4>
        {#if isLoading.loading}<div class="loader"></div>{/if}
    </span>
    <p>
        {#if language}
            It looks like the toolchain for the {language} programming language needs
            to be updated or installed.
        {/if}

        {#if component}
            It looks like the component {component} needs to be updated or installed.
        {/if}
    </p>
    <span>
        <span></span>
        <span class="buttons">
            <button onclick={() => install()}>Install</button>
            <button onclick={onclose} class="outline">Dismiss</button>
            <button
                class="nostyle"
                title="Without {language} installed, you will only be able to view this project and cannot build the necessary components."
            >
                <Question />
            </button>
        </span>
    </span>
</section>

<style>
    section {
        width: 300px;
        box-shadow:
            0 2px 8px 0 rgba(0, 0, 0, 0.2),
            0 4px 20px 0 rgba(0, 0, 0, 0.19);
        position: fixed;
        bottom: 50px;
        right: 50px;
        border-radius: 10px;
        padding: 10px;
        z-index: 100;
        background-color: white;
        display: flex;
        flex-direction: column;
        justify-content: space-between;
    }

    .buttons {
        display: flex;
        align-items: center;
        gap: 1px;
    }

    .nostyle {
        padding-left: 2px;
    }

    section > span {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    p {
        font-size: 12px;
    }

    h4 {
        margin: 0;
        display: flex;
        align-items: center;
        gap: 12px;
    }

    .loader {
        border: 2px solid lightgrey;
        border-radius: 50%;
        border-top: 2px solid black;
        width: 14px;
        height: 14px;
        -webkit-animation: spin 1s linear infinite;
        animation: spin 1s linear infinite;
    }

    @-webkit-keyframes spin {
        0% {
            -webkit-transform: rotate(0deg);
        }
        100% {
            -webkit-transform: rotate(360deg);
        }
    }

    @keyframes spin {
        0% {
            transform: rotate(0deg);
        }
        100% {
            transform: rotate(360deg);
        }
    }
</style>
