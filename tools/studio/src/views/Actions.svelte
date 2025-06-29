<script lang="ts">
    import ace from "ace-builds";
    import "ace-builds/esm-resolver";

    import { onMount } from "svelte";

    let editorElement: HTMLElement;

    onMount(() => {
        const templateEditor = ace.edit(editorElement);
        templateEditor.setTheme("ace/theme/monokai");
    });
</script>

<section id="actions-center" class="center">
    <section id="action-editor" bind:this={editorElement}></section>
    <section id="action-terminal"></section>
</section>

<style>
    .center {
        width: calc(100vw - 475px);
        height: calc(100vh - 41px);
    }

    #actions-center {
        display: flex;
        overflow: hidden;
    }

    #action-editor,
    #action-terminal {
        width: 50%;
        height: 100%;
    }
</style>
